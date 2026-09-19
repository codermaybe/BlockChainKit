# BlockchainKit

BlockchainKit is a non-custodial desktop toolkit for performing and observing EVM and Solana operations locally. Its product model prioritizes correctness, maintainability, and interaction quality over web portability or commercial growth.

## Language

**Desktop Product**:
The sole supported application form, installed and executed on the user's machine; a feature need not remain compatible with a standalone browser deployment.
_Avoid_: Web app, cross-platform web product

**Local Execution**:
Blockchain operations, secret handling, and long-running work performed on the user's device rather than by a hosted application backend.
_Avoid_: Client-side execution, browser execution

**Non-Custodial**:
A trust model in which BlockchainKit never transfers control of wallet secrets to a remote service.
_Avoid_: Cloud wallet, hosted signer

**Operation**:
A user-intended blockchain action or query with explicit inputs, validation, execution state, and an observable outcome.
_Avoid_: Task, request, action

**Native Core**:
The authoritative local runtime that owns blockchain communication, validation, secrets, execution state, persistence, file access, and compute-intensive work.
_Avoid_: Backend, Rust backend, implementation layer

**Interaction Layer**:
The React-based presentation runtime that owns drafts and user interaction but is never authoritative for execution or secret handling.
_Avoid_: Frontend logic, web app

**Operation Record**:
The durable, non-secret account of an Operation's immutable plan, lifecycle, progress, and outcome; it may survive application restarts.
_Avoid_: Task cache, log entry

**Prepared Plan**:
The immutable, Native-Core-validated form of an Operation's intended inputs and observed execution context, identified by a digest that changes whenever the plan changes.
_Avoid_: Form state, transaction draft, request payload

**Session Secret**:
A wallet secret held only for the active application session and forgotten when the session ends.
_Avoid_: Saved key, cached private key

**Write Operation**:
One independently tracked attempt to cause exactly one state-changing blockchain transaction, including its preparation, submission, reconciliation, and outcome.
_Avoid_: Write call, send request

**Batch**:
An immutable, user-reviewed collection of child Operations within one Chain Session and Protocol Family, authorized together but executed and recorded independently; an initial write Batch uses one Session Identity.
_Avoid_: Batch transaction, bulk write

**Verified Platform**:
A desktop operating-system target on which BlockchainKit's packaged application and critical workflows are exercised, not merely compiled.
_Avoid_: Supported build, CI platform

**Build-Only Platform**:
A desktop target kept compilation-compatible by CI without a claim that packaged runtime behavior has been verified.
_Avoid_: Supported platform

**Legacy Feature**:
An existing behavior or screen used as evidence of a possible user need, without any promise of preservation in the redesigned product.
_Avoid_: Requirement, compatibility contract

**Capability**:
A coherent user outcome that BlockchainKit intentionally supports through one or more Operations and a verified interaction flow.
_Avoid_: Page, menu item, existing component

**Operator**:
A technically proficient developer or chain operator who uses BlockchainKit to inspect, debug, and deliberately execute blockchain behavior.
_Avoid_: Consumer, wallet user, DeFi user

**Workbench**:
The product as a whole: a graphical local environment for preparing Operations, inspecting live chain state, executing deliberate writes, and reconciling outcomes.
_Avoid_: Wallet, dashboard, toolbox

**Connection Profile**:
A durable, non-secret definition of a protocol family, network identity, and RPC endpoint that can be selected for debugging.
_Avoid_: Network setting, global RPC

**Connection Credential**:
Session-bound secret material used to authenticate an RPC connection without becoming part of its durable Connection Profile.
_Avoid_: Saved API key, credentialed RPC URL

**Chain Session**:
A restorable but non-authoritative debugging context that selects one Connection Profile and keeps feature drafts separate from other sessions; runtime connections and secrets are not part of it.
_Avoid_: Workspace, provider instance, open connection

**Protocol Family**:
A blockchain interaction model whose accounts, transactions, fees, confirmation, and program semantics must remain internally coherent; EVM and Solana are distinct Protocol Families.
_Avoid_: Chain type, network

**Session Identity**:
A session-bound signing identity used by an Operator to prepare and authorize Operations without implying durable wallet custody or recovery.
_Avoid_: Wallet, account store, saved signer

**Contract Target**:
A non-secret, reusable reference to a contract at a specific address in a Chain Session, together with the interface knowledge needed to inspect and interact with it.
_Avoid_: Contract instance, ABI form, saved contract

**Observed Network Identity**:
The protocol-specific network identity reported by a live RPC connection and compared with the identity expected by its Connection Profile before execution.
_Avoid_: Selected chain, network label

**Indexed Data Source**:
An optional external service that supplies derived or historical chain data with explicit provider, coverage, and freshness provenance; it never replaces live RPC evidence required to prepare a Write Operation.
_Avoid_: Explorer truth, RPC equivalent

**RPC Console**:
A Workbench Capability for issuing explicit protocol RPC methods with raw parameters and inspecting the exact request, response, timing, provenance, and risk classification.
_Avoid_: API tester, provider debug page

**Chain Inspector**:
A Workbench Capability for inspecting accounts, blocks, transactions, receipts, and logs through connected, type-specific views of protocol objects.
_Avoid_: Block explorer, separate account/block/transaction tools

**Codec Scratchpad**:
A local-only Workbench surface for ad hoc encoding, decoding, and unit conversion outside a Chain Session or Operation.
_Avoid_: Converter page, codec workflow

**Transaction Lab**:
The Workbench Capability that owns the common lifecycle for constructing, simulating, freezing, signing, broadcasting, and reconciling protocol transactions, regardless of which feature produced the transaction intent.
_Avoid_: Transfer page, signer service, contract write screen

**Finite Operation**:
A bounded Operation that performs one remote request or finite unit of work and records one terminal outcome without ongoing observation or a chain-changing transaction.
_Avoid_: Read task, query job

**Observation Operation**:
An explicitly started, bounded Operation that follows live or historical protocol activity using declared filters and checkpoints without implying an unattended permanent monitor.
_Avoid_: Listener, background watcher, live task

**Local Operation**:
A tracked on-device Operation whose computation or file work needs progress, cancellation, recovery, or a durable artifact; trivial validation and instantaneous conversion are not Operations.
_Avoid_: Every local action, utility task

**Effect Class**:
An Operation's external effect and risk classification—such as read, broadcast, node administration, or unknown—which is independent of its lifecycle type.
_Avoid_: Operation type, permission level

**Indeterminate Outcome**:
An Operation outcome that cannot yet be established from available evidence after work may have reached an external system; it is not a failure and may require later reconciliation.
_Avoid_: Timeout failure, retryable error, cancelled

**Diagnostic Trace**:
The ordered, non-secret evidence of what an Operation actually did and observed, preserving protocol and failure detail beyond its stable error summary.
_Avoid_: Debug log, friendly error, stack trace

**Executable Artifact**:
A non-secret serialized result, such as an unbroadcast signed transaction, that can cause an external effect when submitted and therefore requires explicit handling.
_Avoid_: Session Secret, harmless export, transaction record

**Managed Artifact**:
A durable file owned and integrity-tracked by the Native Core as part of an Operation Record, distinct from a user-owned exported copy.
_Avoid_: Export, temporary file, database blob

**Safety Policy**:
The Operator-selected, application-wide posture that either applies interactive risk gates (`Guarded`) or delegates those risk decisions to the Operator for the current run (`Unrestricted`), without weakening execution or data-integrity invariants.
_Avoid_: RPC unsafe mode, disable security
