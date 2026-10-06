//! The shared bounded HTTP transport. Protocol decoding stays with each adapter.
use crate::ports::chain::ChainCallError;
use std::time::Duration;
pub(crate) struct HttpTransport {
    client: reqwest::Client,
    limit: u64,
}
impl HttpTransport {
    pub(crate) fn new(timeout: Duration, limit: u64) -> Result<Self, ChainCallError> {
        if limit == 0 {
            return Err(ChainCallError::Internal {
                reason: "HTTP byte limit must be positive".into(),
            });
        }
        let client = reqwest::Client::builder()
            .timeout(timeout + Duration::from_millis(500))
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| ChainCallError::Internal {
                reason: "HTTP client construction failed".into(),
            })?;
        Ok(Self { client, limit })
    }
    pub(crate) async fn read(
        &self,
        url: &str,
        post: Option<&serde_json::Value>,
        credential_active: bool,
    ) -> Result<Vec<u8>, ChainCallError> {
        let request = match post {
            Some(body) => self.client.post(url).json(body),
            None => self.client.get(url),
        };
        let mut response = request
            .send()
            .await
            .map_err(|_| ChainCallError::Transport {
                kind: "transport",
                status: None,
                note: "HTTP request failed".into(),
            })?;
        let status = response.status();
        if response.content_length().is_some_and(|n| n > self.limit) {
            return Err(ChainCallError::TooLarge {
                size: response.content_length().unwrap_or(self.limit + 1),
                limit: self.limit,
            });
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| ChainCallError::Transport {
                kind: "body",
                status: Some(status.as_u16()),
                note: "HTTP response streaming failed".into(),
            })?
        {
            let size = bytes.len().saturating_add(chunk.len()) as u64;
            if size > self.limit {
                return Err(ChainCallError::TooLarge {
                    size,
                    limit: self.limit,
                });
            }
            bytes.extend_from_slice(&chunk);
        }
        if !status.is_success() {
            return Err(ChainCallError::Transport {
                kind: "status",
                status: Some(status.as_u16()),
                note: if credential_active {
                    "[credential-redacted response body omitted]".into()
                } else {
                    String::from_utf8_lossy(&bytes).into_owned()
                },
            });
        }
        Ok(bytes)
    }
}
