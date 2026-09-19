import { useRef, useState } from 'react'

import { Field } from '../../components/Field'
import type { Adapter, Method, Scenario, StartRequest } from '../../native/types'

type ScenarioKind = Scenario['kind']
type MethodKind = Method['kind']

interface FormState {
  adapterKind: 'fake' | 'json_rpc'
  scenarioKind: ScenarioKind
  delayMs: string
  valueHex: string
  chainId: string
  errorCode: string
  errorMessage: string
  malformedBody: string
  endpoint: string
  methodKind: MethodKind
  address: string
  expectedNetwork: string
}

const INITIAL: FormState = {
  adapterKind: 'fake',
  scenarioKind: 'success',
  delayMs: '0',
  valueHex: '0x1',
  chainId: '0x1',
  errorCode: '-32000',
  errorMessage: 'node is busy',
  malformedBody: 'not json',
  endpoint: 'http://127.0.0.1:8545',
  methodKind: 'chain_id',
  address: '0x1111111111111111111111111111111111111111',
  expectedNetwork: '',
}

/** Draft form for starting an account-inspection Operation. Draft state is
 *  React-owned; validation and lifecycle belong to the Native Core, and core
 *  errors surface through the persistent error panel. */
export function StartForm({
  busy,
  onStart,
}: {
  busy: boolean
  onStart: (request: StartRequest, credential: string | null) => void
}) {
  const [form, setForm] = useState<FormState>(INITIAL)
  const credentialInput = useRef<HTMLInputElement>(null)
  const patch = (partial: Partial<FormState>) => setForm((current) => ({ ...current, ...partial }))

  const submit = (event: React.FormEvent) => {
    event.preventDefault()
    const method: Method =
      form.methodKind === 'chain_id'
        ? { kind: 'chain_id' }
        : form.methodKind === 'balance'
          ? { kind: 'balance', address: form.address.trim() }
          : { kind: 'transaction_count', address: form.address.trim() }
    const scenario: Scenario = buildScenario(form)
    const adapter: Adapter =
      form.adapterKind === 'fake'
        ? { kind: 'fake', scenario }
        : {
            kind: 'json_rpc',
            endpoint: form.endpoint.trim(),
            credential_ref: null,
          }
    const credential =
      form.adapterKind === 'json_rpc' && credentialInput.current?.value
        ? credentialInput.current.value
        : null
    if (credentialInput.current) {
      credentialInput.current.value = ''
    }
    onStart({
      request_id: crypto.randomUUID(),
      adapter,
      method,
      expected_network: form.expectedNetwork.trim() === '' ? null : form.expectedNetwork.trim(),
      source_operation_id: null,
    }, credential)
  }

  return (
    <form className="start-form" onSubmit={submit} aria-label="Start account inspection">
      <h2>Start Operation</h2>

      <Field label="Adapter" htmlFor="adapter-kind" hint="fake runs in-process and needs no network">
        <select
          id="adapter-kind"
          value={form.adapterKind}
          onChange={(event) => patch({ adapterKind: event.target.value as FormState['adapterKind'] })}
        >
          <option value="fake">fake</option>
          <option value="json_rpc">json_rpc</option>
        </select>
      </Field>

      {form.adapterKind === 'fake' ? (
        <>
          <Field label="Scenario" htmlFor="scenario-kind">
            <select
              id="scenario-kind"
              value={form.scenarioKind}
              onChange={(event) => patch({ scenarioKind: event.target.value as ScenarioKind })}
            >
              <option value="success">success</option>
              <option value="rpc_error">rpc_error</option>
              <option value="malformed">malformed</option>
              <option value="hang">hang (timeout)</option>
            </select>
          </Field>
          {form.scenarioKind !== 'hang' ? (
            <Field label="Delay (ms)" htmlFor="scenario-delay">
              <input
                id="scenario-delay"
                inputMode="numeric"
                value={form.delayMs}
                onChange={(event) => patch({ delayMs: event.target.value })}
              />
            </Field>
          ) : null}
          {form.scenarioKind === 'success' ? (
            <Field label="Result value (hex)" htmlFor="scenario-value">
              <input
                id="scenario-value"
                value={form.valueHex}
                onChange={(event) => patch({ valueHex: event.target.value })}
              />
            </Field>
          ) : null}
          {form.scenarioKind === 'rpc_error' ? (
            <>
              <Field label="RPC error code" htmlFor="scenario-code">
                <input
                  id="scenario-code"
                  inputMode="numeric"
                  value={form.errorCode}
                  onChange={(event) => patch({ errorCode: event.target.value })}
                />
              </Field>
              <Field label="RPC error message" htmlFor="scenario-message">
                <input
                  id="scenario-message"
                  value={form.errorMessage}
                  onChange={(event) => patch({ errorMessage: event.target.value })}
                />
              </Field>
            </>
          ) : null}
          {form.scenarioKind === 'malformed' ? (
            <Field label="Raw malformed body" htmlFor="scenario-body">
              <input
                id="scenario-body"
                value={form.malformedBody}
                onChange={(event) => patch({ malformedBody: event.target.value })}
              />
            </Field>
          ) : null}
          <Field label="Reported chain id" htmlFor="scenario-chain">
            <input
              id="scenario-chain"
              value={form.chainId}
              onChange={(event) => patch({ chainId: event.target.value })}
            />
          </Field>
        </>
      ) : (
        <>
          <Field
            label="JSON-RPC endpoint"
            htmlFor="endpoint"
            hint="use {credential} where the separate session credential belongs"
          >
            <input
              id="endpoint"
              type="text"
              value={form.endpoint}
              onChange={(event) => patch({ endpoint: event.target.value })}
              placeholder="https://rpc.example/v1"
            />
          </Field>
          <Field
            label="Session credential (optional)"
            htmlFor="connection-credential"
            hint="imported into Native Core session memory; this control clears after submit"
          >
            <input
              id="connection-credential"
              ref={credentialInput}
              type="password"
              autoComplete="off"
              defaultValue=""
            />
          </Field>
        </>
      )}

      <Field label="Method" htmlFor="method-kind">
        <select
          id="method-kind"
          value={form.methodKind}
          onChange={(event) => patch({ methodKind: event.target.value as MethodKind })}
        >
          <option value="chain_id">eth_chainId</option>
          <option value="balance">eth_getBalance</option>
          <option value="transaction_count">eth_getTransactionCount</option>
        </select>
      </Field>

      {form.methodKind !== 'chain_id' ? (
        <Field label="Address" htmlFor="method-address">
          <input
            id="method-address"
            value={form.address}
            onChange={(event) => patch({ address: event.target.value })}
          />
        </Field>
      ) : null}

      <Field label="Expected chain id (optional)" htmlFor="expected-network" hint="mismatch fails before the read stage">
        <input
          id="expected-network"
          value={form.expectedNetwork}
          onChange={(event) => patch({ expectedNetwork: event.target.value })}
          placeholder="0x1"
        />
      </Field>

      <button type="submit" disabled={busy}>
        {busy ? 'Starting…' : 'Start'}
      </button>
    </form>
  )
}

function buildScenario(form: FormState): Scenario {
  const delayMs = Number.parseInt(form.delayMs, 10)
  const safeDelay = Number.isFinite(delayMs) && delayMs >= 0 ? delayMs : 0
  switch (form.scenarioKind) {
    case 'success':
      return { kind: 'success', delay_ms: safeDelay, value_hex: form.valueHex.trim(), chain_id: form.chainId.trim() }
    case 'rpc_error':
      return {
        kind: 'rpc_error',
        delay_ms: safeDelay,
        code: Number.parseInt(form.errorCode, 10) || -32000,
        message: form.errorMessage,
        chain_id: form.chainId.trim(),
      }
    case 'malformed':
      return { kind: 'malformed', delay_ms: safeDelay, body: form.malformedBody, chain_id: form.chainId.trim() }
    case 'hang':
      return { kind: 'hang', chain_id: form.chainId.trim() }
  }
}
