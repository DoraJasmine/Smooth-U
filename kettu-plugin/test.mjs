import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import path from 'node:path'
import test from 'node:test'
import { pathToFileURL } from 'node:url'

const PLUGIN_DIR = import.meta.dirname
const DEFAULT_PLUGIN_API_DIR = 'E:\\Downloads\\Kettu-main\\packages\\plugin-api'
const PLUGIN_API_DIR = process.env.KETTU_PLUGIN_API || DEFAULT_PLUGIN_API_DIR

let testingMod
let checksMod
let capabilities
try {
  testingMod = await import(pathToFileURL(path.join(PLUGIN_API_DIR, 'testing.mjs')).href)
  checksMod = await import(pathToFileURL(path.join(PLUGIN_API_DIR, 'checks.mjs')).href)
  capabilities = JSON.parse(readFileSync(path.join(PLUGIN_API_DIR, 'capabilities.json'), 'utf8'))
} catch (err) {
  throw new Error(
    `Could not load Kettu plugin-api test harness from "${PLUGIN_API_DIR}". ` +
      `Set KETTU_PLUGIN_API to the directory containing testing.mjs and checks.mjs. ` +
      `Original error: ${err instanceof Error ? err.message : String(err)}`,
  )
}

const { loadPlugin } = testingMod
const manifest = JSON.parse(readFileSync(path.join(PLUGIN_DIR, 'plugin.json'), 'utf8'))
const scriptSource = readFileSync(path.join(PLUGIN_DIR, 'sh.kettu', 'main.js'), 'utf8')
const LISTENER_NAME = 'Smooth U Bridge'
const SECRET_SEGMENT = 'x'.repeat(32)

const VALID_CATEGORIES = new Set([
  'bots',
  'notifications',
  'devtools',
  'productivity',
  'integration',
  'desktop',
])

const KNOWN_PERMISSIONS = new Set(
  Array.isArray(capabilities?.permissions)
    ? capabilities.permissions.map((p) => p.permission)
    : [],
)

function makeSession(overrides = {}) {
  return {
    id: 'sess_1',
    title: 'Fix taskbar layout',
    projectKey: 'proj_smooth_u',
    projectName: 'Smooth-U',
    project: 'D:\\Smooth-U',
    agent: 'claude-code',
    model: 'claude-opus-4',
    state: 'running',
    doing: 'edit',
    parentId: null,
    origin: 'user',
    attention: 'none',
    waiting: 0,
    activity: { entry: 'tool_1', kind: 'edit', startedAt: 1_798_598_395_000 },
    plan: { done: 2, total: 5, current: 3 },
    background: {
      commands: 0,
      subagents: 1,
      monitors: 0,
      workflows: 0,
      scheduled: 0,
      other: false,
      reportsBack: true,
    },
    lastTurn: null,
    createdAt: 1_798_598_000_000,
    updatedAt: 1_798_598_399_000,
    archived: false,
    ...overrides,
  }
}

function makeAccount(overrides = {}) {
  return {
    accountKey: 'abc123',
    hostId: 'host_opaque_1',
    agentId: 'claude-code',
    harnessId: 'claude-code',
    agentName: 'Claude Code',
    planLabel: 'Claude Max',
    planTier: '5x',
    accountKind: 'account',
    status: 'ok',
    updatedAt: 1_798_598_380_000,
    windows: [
      {
        window: 'five_hour',
        label: 'Session',
        usedPercent: 24.5,
        remainingPercent: 75.5,
        resetsAt: 1_798_605_600_000,
        updatedAt: 1_798_598_380_000,
        state: 'ok',
        extraUsage: false,
        models: null,
      },
    ],
    ...overrides,
  }
}

async function flush() {
  for (let i = 0; i < 6; i++) {
    await new Promise((resolve) => setImmediate(resolve))
  }
}

test('manifest validation passes with zero errors and uses valid checks.mjs conventions', () => {
  assert.equal(manifest.$schema, 'https://agent-plugins.org/schemas/1.1.0/plugin.schema.json')
  assert.equal(manifest.name, 'smooth-u-bridge')
  assert.equal(manifest.displayName, 'Smooth U Bridge')
  assert.equal(manifest.version, '0.1.0')
  assert.equal(manifest.license, 'MIT')
  assert.ok(VALID_CATEGORIES.has(manifest.category), `invalid category: ${manifest.category}`)
  assert.ok(manifest.locales?.en?.name && manifest.locales?.['zh-CN']?.name)

  const ext = manifest.extensions?.['sh.kettu']
  assert.ok(ext, 'missing extensions["sh.kettu"]')
  assert.equal(ext.format, 1)
  assert.equal(ext.api, 1)
  assert.equal(ext.script, './sh.kettu/main.js')
  assert.equal(ext.kettu, '>=0.1.100')
  assert.deepEqual(ext.permissions, [
    'sessions.summary',
    'usage.read',
    'background',
    'network.listen',
    'requests.answer',
  ])
  for (const perm of ext.permissions) {
    assert.ok(KNOWN_PERMISSIONS.has(perm), `unknown permission in capabilities.json: ${perm}`)
  }

  assert.deepEqual(ext.background, { start: true, every: '1m' })
  assert.equal(ext.channels.length, 1)
  assert.equal(ext.channels[0].id, 'smooth-u')
  assert.ok(ext.channels[0].title.en && ext.channels[0].title['zh-CN'])
  assert.equal(ext.views.length, 1)
  assert.equal(ext.views[0].id, 'status')
  assert.equal(ext.views[0].kind, 'page')
  assert.equal(ext.views[0].page, true)
  assert.ok(ext.views[0].title.en && ext.views[0].title['zh-CN'])

  // Ensure our sessions.list option set conforms to checks.mjs
  const checked = checksMod.sessions['sessions.list']({
    origins: ['user', 'subagent', 'routine', 'task', 'bot_main', 'bot_work'],
    includeSubagents: true,
    limit: 200,
  })
  assert.equal(checked.limit, 200)
  assert.ok(checked.origins.has('subagent'))

  // Ensure executable code does not reference forbidden QuickJS / Node / DOM globals
  const codeOnly = scriptSource
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/\/\/.*$/gm, '')
  assert.doesNotMatch(codeOnly, /\bsetInterval\b/)
  assert.doesNotMatch(codeOnly, /\bfetch\s*\(/)
  assert.doesNotMatch(codeOnly, /\bBuffer\b/)
  assert.doesNotMatch(codeOnly, /\bcrypto\b/)
  assert.doesNotMatch(codeOnly, /\bIntl\b/)
  assert.doesNotMatch(codeOnly, /\bprocess\b/)
})

test('startup opens network.listen and sets safe status without leaking secret URL', async () => {
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessions: [makeSession()],
    usageLimits: [makeAccount()],
  })
  await flush()

  assert.ok(plugin.listening.has(LISTENER_NAME))
  assert.ok(plugin.statuses.length > 0)
  for (const status of plugin.statuses) {
    if (status === null) continue
    assert.ok(status.length <= 120, `status exceeds 120 chars: ${status.length}`)
    assert.ok(!status.includes(SECRET_SEGMENT), 'secret leaked in status.set')
    assert.ok(!status.includes('http://'), 'URL leaked in status.set')
  }
  for (const entry of plugin.logs) {
    assert.ok(!entry.text.includes(SECRET_SEGMENT), 'secret leaked in logs')
  }
})

test('GET /health returns protocol version, rev, and canAnswer', async () => {
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessions: [makeSession()],
    usageLimits: [makeAccount()],
  })
  await flush()

  const res = await plugin.request(LISTENER_NAME, { path: '/health' })
  assert.equal(res.status, 200)
  const body = JSON.parse(res.body)
  assert.equal(body.ok, true)
  assert.equal(body.version, 1)
  assert.equal(typeof body.rev, 'number')
  assert.equal(body.canAnswer, true)

  const wrongMethod = await plugin.request(LISTENER_NAME, { method: 'POST', path: '/health' })
  assert.equal(wrongMethod.status, 405)
})

test('GET /state returns full BridgeState v1 with subagent parentId, limits, and 304 caching', async () => {
  let sessions = [
    makeSession({ id: 'sess_parent', parentId: null, origin: 'user' }),
    makeSession({
      id: 'sess_sub',
      title: 'Run checks',
      parentId: 'sess_parent',
      origin: 'subagent',
      background: null,
      updatedAt: 1_798_598_400_000,
    }),
  ]
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessionsList: () => ({ sessions }),
    usageLimitsList: () => ({ hostId: 'host_opaque_1', accounts: [makeAccount()] }),
  })
  await flush()

  const res1 = await plugin.request(LISTENER_NAME, { path: '/state' })
  assert.equal(res1.status, 200)
  assert.match(res1.headers['content-type'], /application\/json/)
  const state = JSON.parse(res1.body)

  assert.equal(state.version, 1)
  assert.equal(state.hostId, 'host_opaque_1')
  assert.equal(state.pluginVersion, '0.1.0')
  assert.equal(state.canAnswer, true)
  assert.equal(state.sessions.length, 2)

  const sub = state.sessions.find((s) => s.id === 'sess_sub')
  assert.ok(sub)
  assert.equal(sub.parentId, 'sess_parent')
  assert.equal(sub.origin, 'subagent')
  assert.equal(sub.project, 'Smooth-U')

  const parent = state.sessions.find((s) => s.id === 'sess_parent')
  assert.deepEqual(parent.background, {
    subagents: 1,
    commands: 0,
    monitors: 0,
    workflows: 0,
    scheduled: 0,
    other: 0,
    reportsBack: true,
  })

  assert.equal(state.limits.accounts.length, 1)
  assert.equal(state.limits.accounts[0].windows[0].windowMinutes, 300)
  assert.equal(res1.headers.etag, `"${state.rev}"`)

  // Conditional If-None-Match -> 304
  const notModEtag = await plugin.request(LISTENER_NAME, {
    path: '/state',
    headers: { 'If-None-Match': `"${state.rev}"` },
  })
  assert.equal(notModEtag.status, 304)
  assert.equal(notModEtag.body, '')

  // Conditional ?since=<rev> -> 304
  const notModSince = await plugin.request(LISTENER_NAME, {
    path: `/state?since=${state.rev}`,
  })
  assert.equal(notModSince.status, 304)
  assert.equal(notModSince.body, '')

  // Future/mismatched since (e.g. after restart) -> 200 full state
  const afterRestart = await plugin.request(LISTENER_NAME, {
    path: `/state?since=${state.rev + 99}`,
  })
  assert.equal(afterRestart.status, 200)

  // Burst of events with no semantic change keeps rev unchanged
  const revBefore = state.rev
  await plugin.emit('session.activityChanged', { session: sessions[0] })
  await plugin.emit('session.activityChanged', { session: sessions[0] })
  await plugin.advance(250)
  const unchanged = await plugin.request(LISTENER_NAME, { path: '/state' })
  assert.equal(JSON.parse(unchanged.body).rev, revBefore)

  // Turn ended with error propagates reliably even if raw lastTurn is null
  sessions = [
    makeSession({ id: 'sess_parent', state: 'ready', doing: null, lastTurn: null }),
    sessions[1],
  ]
  await plugin.emit('session.turnEnded', {
    session: sessions[0],
    outcome: 'error',
    durationMs: 1200,
  })
  await plugin.advance(250)
  const afterError = JSON.parse((await plugin.request(LISTENER_NAME, { path: '/state' })).body)
  assert.equal(afterError.rev, revBefore + 1)
  const failedParent = afterError.sessions.find((s) => s.id === 'sess_parent')
  assert.equal(failedParent.lastTurn.outcome, 'error')
})

test('channel.notice tracks permission requests and POST /answer validates and prevents double-answers', async () => {
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessions: [makeSession()],
    usageLimits: [makeAccount()],
  })
  await flush()

  await plugin.emit('channel.notice', {
    channel: 'smooth-u',
    kind: 'permission',
    title: 'Run shell command',
    request: {
      id: 'req_123',
      tool: 'Bash',
      kind: 'execute',
      command: 'cargo test',
      paths: [],
    },
  })

  const stateRes = await plugin.request(LISTENER_NAME, { path: '/state' })
  const state = JSON.parse(stateRes.body)
  assert.equal(state.requests.length, 1)
  assert.equal(state.requests[0].id, 'req_123')
  assert.equal(state.requests[0].command, 'cargo test')

  // Invalid decision -> 400
  const badDecision = await plugin.request(LISTENER_NAME, {
    method: 'POST',
    path: '/answer',
    body: { request: 'req_123', decision: 'allow_always' },
  })
  assert.equal(badDecision.status, 400)

  // Invalid JSON -> 400
  const badJson = await plugin.request(LISTENER_NAME, {
    method: 'POST',
    path: '/answer',
    body: '{not-json',
  })
  assert.equal(badJson.status, 400)

  // Unknown request -> 404
  const unknown = await plugin.request(LISTENER_NAME, {
    method: 'POST',
    path: '/answer',
    body: { request: 'req_missing', decision: 'deny' },
  })
  assert.equal(unknown.status, 404)

  // Valid allow_once -> 200 and calls requests.answer with from: 'Smooth U'
  const ok = await plugin.request(LISTENER_NAME, {
    method: 'POST',
    path: '/answer',
    body: { request: 'req_123', decision: 'allow_once' },
  })
  assert.equal(ok.status, 200)
  assert.deepEqual(JSON.parse(ok.body), { ok: true, request: 'req_123', decision: 'allow_once' })
  assert.deepEqual(plugin.answers, [
    { request: 'req_123', decision: 'allow_once', from: 'Smooth U' },
  ])

  // Second attempt returns 409 (already answered)
  const duplicate = await plugin.request(LISTENER_NAME, {
    method: 'POST',
    path: '/answer',
    body: { request: 'req_123', decision: 'deny' },
  })
  assert.equal(duplicate.status, 409)

  // Second request answered with deny -> 200
  await plugin.emit('channel.notice', {
    channel: 'smooth-u',
    kind: 'permission',
    title: 'Delete file',
    request: { id: 'req_456', tool: 'Bash', kind: 'execute', command: 'rm temp', paths: ['temp'] },
  })
  const denied = await plugin.request(LISTENER_NAME, {
    method: 'POST',
    path: '/answer',
    body: { request: 'req_456', decision: 'deny' },
  })
  assert.equal(denied.status, 200)
  assert.equal(plugin.answers.length, 2)
  assert.deepEqual(plugin.answers[1], { request: 'req_456', decision: 'deny', from: 'Smooth U' })

  // Never log command text
  for (const entry of plugin.logs) {
    assert.ok(!entry.text.includes('cargo test'), 'command leaked in logs')
    assert.ok(!entry.text.includes('rm temp'), 'command leaked in logs')
  }
})

test('GET /events opens SSE stream and delivers initial and live state updates', async () => {
  let currentSessions = [makeSession({ id: 'sess_1', state: 'running' })]
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessionsList: () => ({ sessions: currentSessions }),
    usageLimits: [makeAccount()],
  })
  await flush()

  // Open SSE stream; filling MAX_SSE_CLIENTS (16) evicts client 1 cleanly so plugin.request resolves
  const stream1Promise = plugin.request(LISTENER_NAME, { path: '/events' })
  await flush()

  currentSessions = [makeSession({ id: 'sess_1', state: 'ready', doing: null })]
  await plugin.emit('session.turnEnded', {
    session: currentSessions[0],
    outcome: 'end_turn',
    durationMs: 500,
  })
  await plugin.advance(250)

  // Evict stream1 by opening 16 more streams (verifies max-client cap & clean finish)
  const extra = []
  for (let i = 0; i < 16; i++) {
    extra.push(plugin.request(LISTENER_NAME, { path: '/events' }))
    await flush()
  }

  const stream1 = await stream1Promise
  assert.equal(stream1.status, 200)
  assert.match(stream1.headers['content-type'], /text\/event-stream/)
  const matches = [...stream1.body.matchAll(/event: state\nid: (\d+)\ndata: (.+)\n\n/g)]
  assert.ok(matches.length >= 2, `expected initial + live SSE state events, got ${matches.length}`)
  const firstState = JSON.parse(matches[0][2])
  const lastState = JSON.parse(matches[matches.length - 1][2])
  assert.ok(lastState.rev > firstState.rev)
  assert.equal(lastState.sessions[0].state, 'ready')
  assert.equal(lastState.sessions[0].lastTurn.outcome, 'end_turn')

  // Suppress unhandled rejection warnings on remaining background streams
  for (const p of extra) p.catch(() => undefined)
})

test('status view renders safe localized summaries in en and zh-CN without secrets', async () => {
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessions: [makeSession()],
    usageLimits: [makeAccount()],
  })
  await flush()

  await plugin.emit('channel.notice', {
    channel: 'smooth-u',
    kind: 'permission',
    title: 'Run tests',
    request: { id: 'req_v1', tool: 'Bash', kind: 'execute', command: 'secret-cmd', paths: [] },
  })

  const enView = await plugin.hook('view.data', { view: 'status', params: {}, locale: 'en' })
  const zhView = await plugin.hook('view.data', { view: 'status', params: {}, locale: 'zh-CN' })

  assert.ok(Array.isArray(enView?.blocks) && enView.blocks.length >= 4)
  assert.ok(Array.isArray(zhView?.blocks) && zhView.blocks.length >= 4)

  const enJson = JSON.stringify(enView)
  const zhJson = JSON.stringify(zhView)
  assert.match(enJson, /Smooth U Bridge/)
  assert.match(enJson, /Pending Approvals/)
  assert.match(zhJson, /Smooth U 桥接/)
  assert.match(zhJson, /待处理审批/)
  assert.ok(!enJson.includes(SECRET_SEGMENT), 'secret leaked in en view')
  assert.ok(!zhJson.includes(SECRET_SEGMENT), 'secret leaked in zh-CN view')
  assert.ok(!enJson.includes('secret-cmd'), 'command leaked in en view')
  assert.ok(!zhJson.includes('secret-cmd'), 'command leaked in zh-CN view')
})

test('background wake keeps a single limits poll timer without leaking', async () => {
  let limitCalls = 0
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessions: [makeSession()],
    usageLimitsList: () => {
      limitCalls += 1
      return { hostId: 'host_1', accounts: [makeAccount()] }
    },
  })
  await flush()
  const initialCalls = limitCalls
  assert.ok(initialCalls >= 1)

  await plugin.advance(60_000)
  assert.ok(limitCalls > initialCalls, 'expected limits poll after 60s')
  assert.ok(plugin.pendingTimers() <= 2, `unexpected timer leak: ${plugin.pendingTimers()}`)

  await plugin.emit('background.wake', { name: 'default', due: Date.now(), missed: 0 })
  await plugin.advance(120_000)
  assert.ok(plugin.pendingTimers() <= 2, `unexpected timer leak after wakes: ${plugin.pendingTimers()}`)
})

test('permission request TTL expiration and cap at 50 plus failed outcome normalization', async () => {
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessions: [
      makeSession({
        id: 'sess_failed',
        state: 'ready',
        doing: null,
        lastTurn: { outcome: 'failed', endedAt: 1_798_598_300_000, durationMs: 500, changedFiles: 0 },
      }),
    ],
    usageLimits: [makeAccount()],
  })
  await flush()

  const s0 = JSON.parse((await plugin.request(LISTENER_NAME, { path: '/state' })).body)
  assert.equal(s0.sessions[0].lastTurn.outcome, 'error')

  for (let i = 1; i <= 55; i++) {
    await plugin.emit('channel.notice', {
      channel: 'smooth-u',
      kind: 'permission',
      title: `Req ${i}`,
      request: { id: `req_${i}`, tool: 'Bash', kind: 'execute', command: null, paths: [] },
    })
  }
  const sCap = JSON.parse((await plugin.request(LISTENER_NAME, { path: '/state' })).body)
  assert.equal(sCap.requests.length, 50)
  assert.equal(sCap.requests[0].id, 'req_6')
  assert.equal(sCap.requests[49].id, 'req_55')

  await plugin.advance(31 * 60_000)
  const expired = await plugin.request(LISTENER_NAME, {
    method: 'POST',
    path: '/answer',
    body: { request: 'req_55', decision: 'allow_once' },
  })
  assert.equal(expired.status, 404)
})

test('requests.answer permission refusal returns 409 and flips canAnswer to false', async () => {
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessions: [makeSession()],
    usageLimits: [makeAccount()],
    answer: async () => {
      throw new Error('User no longer sends permission requests to this channel')
    },
  })
  await flush()

  await plugin.emit('channel.notice', {
    channel: 'smooth-u',
    kind: 'permission',
    title: 'Run command',
    request: { id: 'req_disabled', tool: 'Bash', kind: 'execute', command: 'echo hi', paths: [] },
  })

  const res = await plugin.request(LISTENER_NAME, {
    method: 'POST',
    path: '/answer',
    body: { request: 'req_disabled', decision: 'allow_once' },
  })
  assert.equal(res.status, 409)
  const health = JSON.parse((await plugin.request(LISTENER_NAME, { path: '/health' })).body)
  assert.equal(health.canAnswer, false)
})

test('session stop/close lifecycle events refresh bridge state promptly', async () => {
  let sessions = [makeSession({ id: 'sess_stop', state: 'running', doing: 'execute' })]
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessionsList: () => ({ sessions }),
  })
  await flush()

  let state = JSON.parse((await plugin.request(LISTENER_NAME, { path: '/state' })).body)
  assert.equal(state.sessions[0].state, 'running')

  // Simulate session stopping without emitting session.turnEnded.
  sessions = [makeSession({ id: 'sess_stop', state: 'closed', doing: null })]
  await plugin.emit('session.closed', { session: sessions[0] })
  await plugin.advance(250)
  await flush()

  state = JSON.parse((await plugin.request(LISTENER_NAME, { path: '/state' })).body)
  assert.equal(state.sessions[0].state, 'closed')
})

test('active-session watchdog polls every 10s while active and cancels when idle', async () => {
  let sessions = [makeSession({ id: 'sess_watch', state: 'running', doing: 'working' })]
  let listCalls = 0
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessionsList: () => {
      listCalls += 1
      return { sessions }
    },
  })
  await flush()
  const callsAfterStart = listCalls
  assert.ok(plugin.pendingTimers() <= 2, `expected at most 2 timers while active, got ${plugin.pendingTimers()}`)

  // Session ends silently (no event emitted): 10s watchdog should detect it well before 60s limits poll.
  sessions = [makeSession({ id: 'sess_watch', state: 'ready', doing: null, background: null })]
  await plugin.advance(10_000)
  await flush()

  assert.ok(listCalls > callsAfterStart, 'expected 10s active watchdog to refresh sessions')
  const state = JSON.parse((await plugin.request(LISTENER_NAME, { path: '/state' })).body)
  assert.equal(state.sessions[0].state, 'ready')

  // Once idle, watchdog must stop: advancing another 20s must not trigger extra polls.
  const callsWhenIdle = listCalls
  await plugin.advance(20_000)
  await flush()
  assert.equal(listCalls, callsWhenIdle, 'watchdog should not poll while idle')
  assert.equal(plugin.pendingTimers(), 1, 'only the 60s limits poll timer should remain when idle')
})

test('terminal failed/errored sessions do not keep 10s active watchdog running', async () => {
  const sessions = [
    makeSession({ id: 'sess_err', state: 'failed', attention: 'error', doing: null, background: null }),
  ]
  let listCalls = 0
  const plugin = loadPlugin(PLUGIN_DIR, {
    sessionsList: () => {
      listCalls += 1
      return { sessions }
    },
  })
  await flush()
  const callsAfterStart = listCalls
  assert.equal(plugin.pendingTimers(), 1, 'failed session must not arm 10s active watchdog')
  await plugin.advance(20_000)
  await flush()
  assert.equal(listCalls, callsAfterStart, 'failed session must not trigger 10s watchdog polls')
})
