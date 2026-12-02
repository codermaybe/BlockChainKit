use super::invalid;
use crate::domain::{
    error::StructuredError,
    power_tools::{VanityProgress, VanityRequest},
};
use alloy_signer_local::PrivateKeySigner;
use rand::{TryRng, rngs::SysRng};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const CAPACITY: usize = 4;
const RETENTION: Duration = Duration::from_secs(300);

#[derive(Default)]
pub struct PowerToolsState {
    jobs: Mutex<HashMap<String, Arc<Job>>>,
}
struct Job {
    started: Instant,
    attempts: AtomicU64,
    cancel: AtomicBool,
    stop: AtomicBool,
    result: Mutex<JobResult>,
}
struct JobResult {
    status: &'static str,
    address: Option<String>,
    key: Option<Zeroizing<String>>,
    error: Option<String>,
    finished: Option<Instant>,
    published: bool,
    publication_error: Option<StructuredError>,
}
/// Contains only public metadata and is safe to persist.
pub(crate) struct VanitySummary {
    pub status: &'static str,
    pub attempts: u64,
    pub elapsed_ms: u64,
    pub address: Option<String>,
    pub error: Option<String>,
}

impl PowerToolsState {
    pub(crate) fn validate(&self, request: &VanityRequest) -> Result<(), StructuredError> {
        let hardware = thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1)
            .min(8);
        if request.workers == 0 || request.workers > hardware {
            return Err(invalid(&format!("workers must be 1..{hardware}")));
        }
        if request.prefix.len() + request.suffix.len() > 10
            || request.prefix.len() + request.suffix.len() == 0
            || !request
                .prefix
                .bytes()
                .chain(request.suffix.bytes())
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(invalid(
                "EOA prefix/suffix must be hexadecimal without 0x, with 1..10 combined characters",
            ));
        }
        if request.max_attempts.is_empty()
            || request.max_attempts.len() > 9
            || !request
                .max_attempts
                .bytes()
                .all(|byte| byte.is_ascii_digit())
        {
            return Err(invalid("max_attempts must be a decimal integer"));
        }
        let attempts: u64 = request
            .max_attempts
            .parse()
            .map_err(|_| invalid("invalid max_attempts"))?;
        if attempts == 0 || attempts > 100_000_000 || !(1..=120).contains(&request.timeout_seconds)
        {
            return Err(invalid(
                "vanity bounds are 1..100000000 attempts and 1..120 seconds",
            ));
        }
        Ok(())
    }

    pub(crate) fn check_capacity(&self) -> Result<(), StructuredError> {
        let mut jobs = self
            .jobs
            .lock()
            .map_err(|_| invalid("vanity state unavailable"))?;
        jobs.retain(|_, job| {
            job.result
                .lock()
                .map(|result| {
                    result
                        .finished
                        .is_none_or(|time| time.elapsed() < RETENTION)
                })
                .unwrap_or(false)
        });
        if jobs.values().any(|job| {
            job.result
                .lock()
                .map(|result| result.finished.is_none())
                .unwrap_or(true)
        }) {
            return Err(invalid(
                "one vanity search is already active; cancel it before starting another",
            ));
        }
        if jobs.len() >= CAPACITY {
            return Err(invalid(
                "four vanity results are retained; wait for five-minute expiry",
            ));
        }
        Ok(())
    }

    pub(crate) fn start(
        self: &Arc<Self>,
        id: String,
        request: VanityRequest,
    ) -> Result<(), StructuredError> {
        let max_attempts: u64 = request
            .max_attempts
            .parse()
            .map_err(|_| invalid("invalid max_attempts"))?;
        let deadline = Duration::from_secs(request.timeout_seconds);
        let job = Arc::new(Job {
            started: Instant::now(),
            attempts: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            result: Mutex::new(JobResult {
                status: "running",
                address: None,
                key: None,
                error: None,
                finished: None,
                published: false,
                publication_error: None,
            }),
        });
        self.jobs
            .lock()
            .map_err(|_| invalid("vanity state unavailable"))?
            .insert(id.clone(), Arc::clone(&job));
        let state = Arc::downgrade(self);
        let worker_job = Arc::clone(&job);
        let expiry_id = id.clone();
        let thread_result = thread::Builder::new()
            .name("vanity-search".into())
            .spawn(move || {
                let prefix: Vec<u8> = request.prefix.bytes().map(hex_nibble).collect();
                let suffix: Vec<u8> = request.suffix.bytes().map(hex_nibble).collect();
                thread::scope(|scope| {
                    let mut handles = Vec::with_capacity(request.workers);
                    for _ in 0..request.workers {
                        let job = Arc::clone(&worker_job);
                        let prefix = &prefix;
                        let suffix = &suffix;
                        match thread::Builder::new()
                            .name("vanity-cpu".into())
                            .spawn_scoped(scope, move || {
                                let mut rng = SysRng;
                                let mut secret = Zeroizing::new([0u8; 32]);
                                while !job.stop.load(Ordering::Relaxed)
                                    && job.started.elapsed() < deadline
                                {
                                    if job
                                        .attempts
                                        .fetch_update(
                                            Ordering::Relaxed,
                                            Ordering::Relaxed,
                                            |count| (count < max_attempts).then_some(count + 1),
                                        )
                                        .is_err()
                                    {
                                        break;
                                    }
                                    if rng.try_fill_bytes(secret.as_mut()).is_err() {
                                        job.fail("operating system entropy unavailable");
                                        break;
                                    }
                                    let Ok(signer) = PrivateKeySigner::from_slice(&secret[..])
                                    else {
                                        continue;
                                    };
                                    let address = signer.address();
                                    if matches_pattern(address.as_slice(), prefix, suffix) {
                                        if let Ok(mut result) = job.result.lock() {
                                            if !job.stop.swap(true, Ordering::AcqRel) {
                                                result.address = Some(format!("{address:#x}"));
                                                result.key = Some(Zeroizing::new(format!(
                                                    "0x{}",
                                                    hex::encode(&secret[..])
                                                )));
                                                result.status = "found";
                                            }
                                        }
                                        break;
                                    }
                                }
                            }) {
                            Ok(handle) => handles.push(handle),
                            Err(_) => {
                                worker_job.fail("could not start vanity CPU worker");
                                break;
                            }
                        }
                    }
                    for handle in handles {
                        if handle.join().is_err() {
                            worker_job.fail("vanity CPU worker stopped unexpectedly");
                        }
                    }
                });
                if let Ok(mut result) = worker_job.result.lock() {
                    if result.status == "running" {
                        result.status = if worker_job.cancel.load(Ordering::Acquire) {
                            "cancelled"
                        } else {
                            "exhausted"
                        };
                    }
                    result.finished = Some(Instant::now());
                }
                drop(worker_job);
                // Expiry is native-owned even if the page never polls again.
                thread::sleep(RETENTION);
                if let Some(state) = state.upgrade() {
                    if let Ok(mut jobs) = state.jobs.lock() {
                        jobs.remove(&expiry_id);
                    }
                }
            });
        if thread_result.is_err() {
            job.fail("could not start vanity coordinator");
            if let Ok(mut jobs) = self.jobs.lock() {
                jobs.remove(&id);
            }
            return Err(invalid("could not start vanity coordinator"));
        }
        Ok(())
    }

    fn job(&self, id: &str) -> Result<Arc<Job>, StructuredError> {
        if id.len() > 20 {
            return Err(invalid("invalid vanity job id"));
        }
        self.jobs
            .lock()
            .map_err(|_| invalid("vanity state unavailable"))?
            .get(id)
            .cloned()
            .ok_or_else(|| invalid("vanity job expired or is unavailable in this session"))
    }
    pub(crate) fn cancel(&self, id: &str) -> Result<(), StructuredError> {
        let job = self.job(id)?;
        let mut result = job
            .result
            .lock()
            .map_err(|_| invalid("vanity result unavailable"))?;
        if result.status == "running" {
            job.cancel.store(true, Ordering::Release);
            job.stop.store(true, Ordering::Release);
            result.status = "cancelled";
        }
        Ok(())
    }
    pub(crate) fn summary(&self, id: &str) -> Result<VanitySummary, StructuredError> {
        let job = self.job(id)?;
        let result = job
            .result
            .lock()
            .map_err(|_| invalid("vanity result unavailable"))?;
        Ok(VanitySummary {
            status: if result.finished.is_some() {
                result.status
            } else {
                "running"
            },
            attempts: job.attempts.load(Ordering::Relaxed),
            elapsed_ms: result
                .finished
                .unwrap_or_else(Instant::now)
                .duration_since(job.started)
                .as_millis() as u64,
            address: result.address.clone(),
            error: result.error.clone(),
        })
    }
    pub(crate) fn publish(&self, id: &str) -> Result<(), StructuredError> {
        self.job(id)?
            .result
            .lock()
            .map_err(|_| invalid("vanity result unavailable"))?
            .published = true;
        Ok(())
    }
    pub(crate) fn publication_failed(&self, id: &str, error: StructuredError) {
        if let Ok(job) = self.job(id) {
            job.stop.store(true, Ordering::Release);
            if let Ok(mut result) = job.result.lock() {
                result.key = None;
                result.publication_error = Some(error);
            }
        }
    }
    pub(crate) fn poll(&self, id: &str) -> Result<VanityProgress, StructuredError> {
        let job = self.job(id)?;
        let result = job
            .result
            .lock()
            .map_err(|_| invalid("vanity result unavailable"))?;
        if let Some(error) = &result.publication_error {
            return Err(error.clone());
        }
        let published = result.published;
        Ok(VanityProgress {
            job_id: id.to_string(),
            status: if published { result.status } else { "running" }.into(),
            attempts: job.attempts.load(Ordering::Relaxed).to_string(),
            elapsed_ms: result
                .finished
                .unwrap_or_else(Instant::now)
                .duration_since(job.started)
                .as_millis() as u64,
            address: if published {
                result.address.clone()
            } else {
                None
            },
            private_key: if published {
                result.key.as_ref().map(|key| key.to_string())
            } else {
                None
            },
            error: if published {
                result.error.clone()
            } else {
                None
            },
        })
    }
}
impl Job {
    fn fail(&self, message: &str) {
        self.stop.store(true, Ordering::Release);
        if let Ok(mut result) = self.result.lock() {
            if result.status == "running" {
                result.status = "failed";
                result.error = Some(message.into());
            }
        }
    }
}
impl Drop for PowerToolsState {
    fn drop(&mut self) {
        if let Ok(jobs) = self.jobs.lock() {
            for job in jobs.values() {
                job.cancel.store(true, Ordering::Release);
                job.stop.store(true, Ordering::Release);
            }
        }
    }
}

fn hex_nibble(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        _ => byte.to_ascii_lowercase() - b'a' + 10,
    }
}
fn matches_pattern(address: &[u8], prefix: &[u8], suffix: &[u8]) -> bool {
    let at = |index: usize| {
        if index % 2 == 0 {
            address[index / 2] >> 4
        } else {
            address[index / 2] & 15
        }
    };
    prefix
        .iter()
        .enumerate()
        .all(|(index, expected)| at(index) == *expected)
        && suffix
            .iter()
            .enumerate()
            .all(|(index, expected)| at(40 - suffix.len() + index) == *expected)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn odd_nibble_prefix_and_suffix_match_without_encoding() {
        let mut address = [0u8; 20];
        address[0] = 0xab;
        address[1] = 0xc0;
        address[18] = 0x0d;
        address[19] = 0xef;
        assert!(matches_pattern(&address, &[10, 11, 12], &[13, 14, 15]));
        assert!(!matches_pattern(&address, &[10, 11, 13], &[13, 14, 15]));
        assert!(!matches_pattern(&address, &[10], &[12, 14, 15]));
        assert_eq!(hex_nibble(b'A'), hex_nibble(b'a'));
    }
}
