// @ts-check
// Smooth U Bridge — Kettu Tier 2 companion plugin (MIT License).
// Clean-room QuickJS implementation exposing BridgeState v1 over Kettu's loopback HTTP listener.
// Security invariants:
// - Never display, store, or log the secret listener URL.
// - Never log command contents or file paths.
// - Never call external hosts or request filesystem/content/control permissions.

const PLUGIN_VERSION = '0.1.0'
const PROTOCOL_VERSION = 1
const LISTENER_NAME = 'Smooth U Bridge'
const CHANNEL_ID = 'smooth-u'
const STATUS_VIEW_ID = 'status'
const ANSWER_FROM = 'Smooth U'

const REFRESH_DEBOUNCE_MS = 200
const ACTIVE_POLL_MS = 10_000
const LIMITS_POLL_MS = 60_000
const REQUEST_TTL_MS = 30 * 60_000
const MAX_PENDING_REQUESTS = 50
const MAX_ANSWERED_IDS = 200
const MAX_SSE_CLIENTS = 16
const MAX_BODY_BYTES = 16 * 1024
const MAX_STATUS_CHARS = 120
const MAX_SESSIONS_LIMIT = 200
const MAX_CLOSED_USER_SESSIONS = 30
const USER_SESSIONS_LIMIT = 100

const ALL_ORIGINS = ['user', 'subagent', 'routine', 'task', 'bot_main', 'bot_work']
const NON_USER_ORIGINS = ['subagent', 'routine', 'task', 'bot_main', 'bot_work']

// ---- State ---------------------------------------------------------------------------------------

/** @type {'starting' | 'listening' | 'error'} */
let listenerState = 'starting'
/** @type {number | null} */
let listenerPort = null
/** @type {string | null} */
let listenerError = null
/** @type {Promise<void> | null} */
let listenerPromise = null

/** @type {string | null} */
let hostId = null
let canAnswer = true
let noticeObserved = false
let permissionNoticeObserved = false

/** @type {any[]} */
let cachedSessions = []
/** @type {{ updatedAt: number | null, accounts: any[] }} */
let cachedLimits = { updatedAt: null, accounts: [] }

/** @type {Map<string, { outcome: string, endedAt: number }>} */
const lastTurnOverrides = new Map()
/** @type {Map<string, { id: string, title: string, kind: string, tool: string, command: string | null, paths: string[], receivedAt: number }>} */
const pendingRequests = new Map()
/** @type {Set<string>} */
const inFlightAnswers = new Set()
/** @type {Set<string>} */
const answeredIds = new Set()
/** @type {Set<string>} */
const sseClients = new Set()

let rev = 1
let lastFingerprint = ''
/** @type {any} */
let currentState = buildStateObject(Date.now())
let currentStateJson = JSON.stringify(currentState)

/** @type {number | null} */
let refreshTimer = null
let refreshInFlight = false
let refreshAgain = false
let pendingLimitsRefresh = false
/** @type {number | null} */
let limitsTimer = null
/** @type {number | null} */
let activePollTimer = null
/** @type {Promise<void> | null} */
let initialRefreshPromise = null

// ---- Helpers -------------------------------------------------------------------------------------

/**
 * Strip any URLs (which might carry secrets) and fold whitespace for safe logs and status lines.
 * @param {unknown} value
 * @param {number} max
 * @returns {string}
 */
function safeText(value, max) {
  const raw = value instanceof Error ? value.message : String(value ?? '')
  const cleaned = raw
    .replace(/https?:\/\/\S+/gi, '[redacted-url]')
    .replace(/\s+/g, ' ')
    .trim()
  return cleaned.length > max ? cleaned.slice(0, max - 1) + '…' : cleaned
}

/**
 * @param {unknown} value
 * @returns {number}
 */
function numOrZero(value) {
  return typeof value === 'number' && Number.isFinite(value) ? value : 0
}

/**
 * @param {unknown} value
 * @returns {number | null}
 */
function numOrNull(value) {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

/**
 * @param {unknown} value
 * @param {number} max
 * @returns {string}
 */
function clip(value, max) {
  const text = typeof value === 'string' ? value.trim() : ''
  return text.length > max ? text.slice(0, max) : text
}

/**
 * Extract a display project name without leaking full local paths when projectName is absent.
 * @param {unknown} project
 * @returns {string}
 */
function projectBasename(project) {
  if (typeof project !== 'string') return ''
  const trimmed = project.replace(/[\\/]+$/, '')
  if (!trimmed) return ''
  const parts = trimmed.split(/[\\/]/)
  return parts[parts.length - 1] || trimmed
}

/**
 * Normalize stop/outcome strings so both `session.turnEnded` ('error') and `SessionLastTurn`
 * ('failed') consistently report 'error' for failed turns.
 * @param {unknown} outcome
 * @returns {string}
 */
function normalizeOutcome(outcome) {
  if (typeof outcome !== 'string' || outcome.trim() === '') return 'end_turn'
  return outcome === 'failed' ? 'error' : outcome
}

/**
 * Infer quota window duration in minutes from window identifier when the host omits it.
 * @param {unknown} windowName
 * @param {unknown} explicitMinutes
 * @returns {number | null}
 */
function inferWindowMinutes(windowName, explicitMinutes) {
  if (typeof explicitMinutes === 'number' && Number.isFinite(explicitMinutes) && explicitMinutes > 0) {
    return explicitMinutes
  }
  if (typeof windowName !== 'string') return null
  const key = windowName.toLowerCase()
  if (key.includes('five_hour') || key === '5h' || key.includes('5_hour') || key.includes('session')) {
    return 300
  }
  if (key.includes('seven_day') || key === '7d' || key.includes('7_day') || key.includes('weekly') || key.includes('week')) {
    return 10_080
  }
  if (key.includes('daily') || key === 'day' || key === '24h') {
    return 1_440
  }
  if (key.includes('monthly') || key === 'month' || key === '30d') {
    return 43_200
  }
  return null
}

/**
 * @param {string} id
 */
function rememberAnswered(id) {
  answeredIds.add(id)
  if (answeredIds.size > MAX_ANSWERED_IDS) {
    const oldest = answeredIds.values().next().value
    if (oldest !== undefined) answeredIds.delete(oldest)
  }
}

/**
 * Prune expired pending requests and cap list size to MAX_PENDING_REQUESTS.
 * @param {number} now
 * @returns {boolean} True if any request was removed.
 */
function prunePendingRequests(now) {
  let changed = false
  for (const [id, item] of pendingRequests) {
    if (now - item.receivedAt > REQUEST_TTL_MS) {
      pendingRequests.delete(id)
      changed = true
    }
  }
  while (pendingRequests.size > MAX_PENDING_REQUESTS) {
    let oldestId = null
    let oldestAt = Infinity
    for (const [id, item] of pendingRequests) {
      if (item.receivedAt < oldestAt) {
        oldestAt = item.receivedAt
        oldestId = id
      }
    }
    if (oldestId === null) break
    pendingRequests.delete(oldestId)
    changed = true
  }
  return changed
}

/**
 * @param {any} raw
 * @returns {any}
 */
function mapSession(raw) {
  const id = String(raw?.id ?? '')
  const state = typeof raw?.state === 'string' ? raw.state : 'ready'
  const override = lastTurnOverrides.get(id) ?? null

  /** @type {{ outcome: string, endedAt: number } | null} */
  let lastTurn = null
  if (state === 'running' || state === 'starting') {
    if (override) lastTurnOverrides.delete(id)
    if (raw?.lastTurn && typeof raw.lastTurn === 'object') {
      lastTurn = {
        outcome: normalizeOutcome(raw.lastTurn.outcome),
        endedAt: numOrZero(raw.lastTurn.endedAt),
      }
    }
  } else {
    const rawTurn =
      raw?.lastTurn && typeof raw.lastTurn === 'object'
        ? {
            outcome: normalizeOutcome(raw.lastTurn.outcome),
            endedAt: numOrZero(raw.lastTurn.endedAt),
          }
        : null

    if (rawTurn && override) {
      if (rawTurn.endedAt >= override.endedAt) {
        lastTurn = rawTurn
        lastTurnOverrides.delete(id)
      } else {
        lastTurn = override
      }
    } else {
      lastTurn = rawTurn ?? override
    }
  }

  const projectName =
    typeof raw?.projectName === 'string' && raw.projectName.trim() !== ''
      ? raw.projectName.trim()
      : projectBasename(raw?.project)

  const activity =
    raw?.activity && typeof raw.activity === 'object'
      ? {
          kind: typeof raw.activity.kind === 'string' ? raw.activity.kind : 'other',
          startedAt: numOrZero(raw.activity.startedAt),
        }
      : null

  const plan =
    raw?.plan && typeof raw.plan === 'object'
      ? {
          done: numOrZero(raw.plan.done),
          total: numOrZero(raw.plan.total),
        }
      : null

  const background =
    raw?.background && typeof raw.background === 'object'
      ? {
          subagents: numOrZero(raw.background.subagents),
          commands: numOrZero(raw.background.commands),
          monitors: numOrZero(raw.background.monitors),
          workflows: numOrZero(raw.background.workflows),
          scheduled: numOrZero(raw.background.scheduled),
          other:
            typeof raw.background.other === 'number'
              ? raw.background.other
              : raw.background.other
                ? 1
                : 0,
          reportsBack: Boolean(raw.background.reportsBack),
        }
      : null

  return {
    id,
    hostId: null,
    title: typeof raw?.title === 'string' && raw.title.length > 0 ? raw.title : null,
    project: projectName,
    parentId: typeof raw?.parentId === 'string' && raw.parentId.length > 0 ? raw.parentId : null,
    origin: typeof raw?.origin === 'string' ? raw.origin : 'user',
    agent: typeof raw?.agent === 'string' ? raw.agent : '',
    model: typeof raw?.model === 'string' && raw.model.length > 0 ? raw.model : null,
    state,
    doing: typeof raw?.doing === 'string' ? raw.doing : null,
    attention: typeof raw?.attention === 'string' ? raw.attention : 'none',
    waiting: numOrZero(raw?.waiting) > 0 ? numOrZero(raw?.waiting) : 0,
    activity,
    plan,
    background,
    lastTurn,
    updatedAt: numOrZero(raw?.updatedAt),
  }
}

/**
 * @param {any} raw
 * @returns {any}
 */
function mapAccount(raw) {
  const windows = Array.isArray(raw?.windows)
    ? raw.windows.map((/** @type {any} */ w) => {
        const usedPercent = numOrNull(w?.usedPercent)
        const remainingPercent =
          numOrNull(w?.remainingPercent) ??
          (usedPercent !== null ? Math.max(0, Math.min(100, 100 - usedPercent)) : null)
        return {
          window: typeof w?.window === 'string' ? w.window : '',
          label: typeof w?.label === 'string' ? w.label : '',
          usedPercent,
          remainingPercent,
          resetsAt: numOrNull(w?.resetsAt),
          windowMinutes: inferWindowMinutes(w?.window, w?.windowMinutes),
          state: typeof w?.state === 'string' ? w.state : null,
          models: Array.isArray(w?.models)
            ? w.models.filter((/** @type {any} */ m) => typeof m === 'string')
            : null,
        }
      })
    : []

  return {
    accountKey: typeof raw?.accountKey === 'string' ? raw.accountKey : '',
    agentId: typeof raw?.agentId === 'string' ? raw.agentId : '',
    harnessId: typeof raw?.harnessId === 'string' ? raw.harnessId : '',
    agentName: typeof raw?.agentName === 'string' ? raw.agentName : '',
    planLabel: typeof raw?.planLabel === 'string' ? raw.planLabel : null,
    planTier: typeof raw?.planTier === 'string' ? raw.planTier : null,
    accountKind: typeof raw?.accountKind === 'string' ? raw.accountKind : null,
    status: typeof raw?.status === 'string' ? raw.status : 'unknown',
    updatedAt: numOrNull(raw?.updatedAt),
    windows,
  }
}

/**
 * @param {number} now
 */
function buildStateObject(now) {
  const requests = [...pendingRequests.values()].sort((a, b) => a.receivedAt - b.receivedAt)
  return {
    version: PROTOCOL_VERSION,
    rev,
    updatedAt: now,
    hostId,
    pluginVersion: PLUGIN_VERSION,
    canAnswer,
    sessions: cachedSessions,
    requests,
    limits: cachedLimits,
  }
}

/**
 * Semantic fingerprint excluding volatile timestamps (`updatedAt`, `limits.updatedAt`) and `rev`.
 * @param {any} state
 * @returns {string}
 */
function fingerprintOf(state) {
  return JSON.stringify({
    version: state.version,
    hostId: state.hostId,
    pluginVersion: state.pluginVersion,
    canAnswer: state.canAnswer,
    sessions: state.sessions,
    requests: state.requests,
    accounts: (state.limits?.accounts ?? []).map((/** @type {any} */ a) => ({
      accountKey: a.accountKey,
      agentId: a.agentId,
      harnessId: a.harnessId,
      agentName: a.agentName,
      planLabel: a.planLabel,
      planTier: a.planTier,
      accountKind: a.accountKind,
      status: a.status,
      windows: a.windows,
    })),
  })
}

/**
 * Format an SSE `state` event frame.
 * @param {number} eventRev
 * @param {string} jsonBody
 * @returns {string}
 */
function formatSseState(eventRev, jsonBody) {
  return `event: state\nid: ${eventRev}\ndata: ${jsonBody}\n\n`
}

/**
 * @param {string} id
 */
function closeSseClient(id) {
  sseClients.delete(id)
  kettu.call('network.finish', id).catch(() => {
    kettu.call('network.close', id).catch(() => undefined)
  })
}

/**
 * Push a chunk to every connected SSE client, pruning any dead stream IDs.
 * @param {string} chunk
 */
function broadcastSse(chunk) {
  for (const id of [...sseClients]) {
    kettu.call('network.write', id, chunk).catch(() => {
      sseClients.delete(id)
      kettu.call('network.close', id).catch(() => undefined)
    })
  }
}

/**
 * Recompute snapshot, bump `rev` strictly on semantic change, and push to SSE subscribers.
 * @param {boolean} [forceInitial]
 */
function commitState(forceInitial = false) {
  const now = Date.now()
  prunePendingRequests(now)
  const candidate = buildStateObject(now)
  const fingerprint = fingerprintOf(candidate)

  if (forceInitial && lastFingerprint === '') {
    lastFingerprint = fingerprint
    currentState = candidate
    currentStateJson = JSON.stringify(currentState)
    updateStatusLine()
    return
  }

  if (fingerprint !== lastFingerprint) {
    rev += 1
    lastFingerprint = fingerprint
    candidate.rev = rev
    currentState = candidate
    currentStateJson = JSON.stringify(currentState)
    broadcastSse(formatSseState(rev, currentStateJson))
    updateStatusLine()
  }
}

/**
 * Update Kettu's short status line under the plugin name. NEVER includes the secret URL.
 */
function updateStatusLine() {
  let line = ''
  if (listenerState === 'error') {
    line = `Bridge error: ${listenerError ?? 'listener failed'}`
  } else if (listenerState === 'starting') {
    line = 'Starting loopback bridge…'
  } else {
    const activeCount = cachedSessions.filter(
      (s) => s.state === 'running' || s.state === 'starting' || s.state === 'awaiting_permission',
    ).length
    const reqCount = pendingRequests.size
    const portPart = listenerPort !== null ? `port ${listenerPort}` : 'listening'
    const parts = [`Listening (${portPart})`]
    if (activeCount > 0) parts.push(`${activeCount} active`)
    if (reqCount > 0) parts.push(`${reqCount} waiting`)
    line = parts.join(' · ')
  }
  const safe = safeText(line, MAX_STATUS_CHARS)
  kettu.call('status.set', safe).catch(() => undefined)
}

// ---- Host Data Fetching --------------------------------------------------------------------------

/**
 * Check whether a session is actively running, waiting on user/auth, or errored.
 * @param {any} session
 * @returns {boolean}
 */
function isActiveSession(session) {
  return (
    session.state === 'running' ||
    session.state === 'starting' ||
    session.state === 'awaiting_permission' ||
    session.state === 'auth_required' ||
    session.state === 'failed' ||
    session.attention === 'permission' ||
    session.attention === 'error' ||
    session.waiting > 0
  )
}

/**
 * Filter mapped sessions so closed historical subagents do not bloat the payload or crowd out
 * active user sessions. Keeps:
 * - all non-closed user/routine/task sessions + up to MAX_CLOSED_USER_SESSIONS newest closed user sessions
 * - all non-closed subagents/bot sessions + closed subagents whose parent session is still non-closed
 * @param {any[]} mapped
 * @returns {any[]}
 */
function filterSessionsForBridge(mapped) {
  const byId = new Map()
  for (const s of mapped) {
    if (!byId.has(s.id) || s.updatedAt >= byId.get(s.id).updatedAt) {
      byId.set(s.id, s)
    }
  }
  const unique = Array.from(byId.values()).sort((a, b) => {
    if (b.updatedAt !== a.updatedAt) return b.updatedAt - a.updatedAt
    return a.id < b.id ? -1 : a.id > b.id ? 1 : 0
  })
  const openIds = new Set()
  for (const s of unique) {
    if (s.state !== 'closed' || isActiveSession(s)) {
      openIds.add(s.id)
    }
  }
  const kept = []
  let closedUserCount = 0
  for (const s of unique) {
    if (s.state !== 'closed' || isActiveSession(s)) {
      kept.push(s)
      continue
    }
    if (s.origin === 'user') {
      if (closedUserCount < MAX_CLOSED_USER_SESSIONS) {
        closedUserCount += 1
        kept.push(s)
      }
      continue
    }
    if (s.parentId && openIds.has(s.parentId)) {
      kept.push(s)
    }
  }
  return kept
}

/**
 * Fetch user sessions separately from subagent/background origins so finished subagents cannot
 * push active user sessions past Kettu's 200-item page cap. Falls back gracefully on older Kettu.
 * @returns {Promise<any[]>}
 */
async function fetchSessions() {
  /** @type {any[]} */
  let rawList = []
  try {
    const [userRes, otherRes] = await Promise.all([
      kettu.call('sessions.list', {
        origins: ['user'],
        includeSubagents: false,
        limit: USER_SESSIONS_LIMIT,
      }),
      kettu.call('sessions.list', {
        origins: NON_USER_ORIGINS,
        includeSubagents: true,
        limit: MAX_SESSIONS_LIMIT,
      }),
    ])
    if (Array.isArray(userRes?.sessions)) rawList.push(...userRes.sessions)
    if (Array.isArray(otherRes?.sessions)) rawList.push(...otherRes.sessions)
  } catch {
    /** @type {{ sessions?: any[] }} */
    let res
    try {
      res = await kettu.call('sessions.list', {
        origins: ALL_ORIGINS,
        includeSubagents: true,
        limit: MAX_SESSIONS_LIMIT,
      })
    } catch {
      try {
        res = await kettu.call('sessions.list', {
          includeSubagents: true,
          limit: MAX_SESSIONS_LIMIT,
        })
      } catch {
        res = await kettu.call('sessions.list', {
          limit: MAX_SESSIONS_LIMIT,
        })
      }
    }
    rawList = Array.isArray(res?.sessions) ? res.sessions : []
  }
  const mapped = rawList.filter((s) => s && typeof s.id === 'string' && !s.archived).map(mapSession)
  return filterSessionsForBridge(mapped)
}

/**
 * Fetch cached subscription quota limits (zero provider requests).
 */
async function refreshLimits() {
  try {
    const res = await kettu.call('usage.limits.list')
    if (typeof res?.hostId === 'string' && res.hostId.length > 0) {
      hostId = res.hostId
    }
    const accounts = Array.isArray(res?.accounts) ? res.accounts.map(mapAccount) : []
    let latestUpdatedAt = null
    for (const acc of accounts) {
      if (acc.updatedAt !== null && (latestUpdatedAt === null || acc.updatedAt > latestUpdatedAt)) {
        latestUpdatedAt = acc.updatedAt
      }
    }
    cachedLimits = { updatedAt: latestUpdatedAt, accounts }
  } catch (err) {
    console.warn('smooth-u-bridge: usage.limits.list failed:', safeText(err, 120))
  }
}

/**
 * Refresh sessions (and optionally limits), coalescing concurrent runs cleanly.
 * @param {{ limits?: boolean, initial?: boolean }} [opts]
 */
async function runRefresh(opts = {}) {
  if (opts.limits) pendingLimitsRefresh = true
  if (refreshInFlight) {
    refreshAgain = true
    return
  }
  refreshInFlight = true
  try {
    do {
      refreshAgain = false
      const doLimits = pendingLimitsRefresh
      pendingLimitsRefresh = false
      try {
        cachedSessions = await fetchSessions()
      } catch (err) {
        console.warn('smooth-u-bridge: sessions.list failed:', safeText(err, 120))
      }
      if (doLimits) {
        await refreshLimits()
      }
      commitState(Boolean(opts.initial))
    } while (refreshAgain)
  } finally {
    refreshInFlight = false
    syncActivePoll()
  }
}

/**
 * Check whether any cached session has live non-terminal work (excluding terminal `failed`/`error` states)
 * or active background subagents/workflows.
 * @returns {boolean}
 */
function hasActiveWork() {
  return cachedSessions.some(
    (s) =>
      s.state === 'running' ||
      s.state === 'starting' ||
      s.state === 'awaiting_permission' ||
      s.state === 'auth_required' ||
      s.attention === 'permission' ||
      s.attention === 'question' ||
      s.waiting > 0 ||
      Boolean(s.background && (s.background.subagents > 0 || s.background.workflows > 0 || s.background.reportsBack)),
  )
}

/**
 * Gentle setTimeout watchdog while sessions are active so dropped turn-end events self-heal within 10s.
 * Cancels immediately once all sessions are idle (never uses setInterval).
 */
function syncActivePoll() {
  if (!hasActiveWork()) {
    if (activePollTimer !== null) {
      clearTimeout(activePollTimer)
      activePollTimer = null
    }
    return
  }
  if (activePollTimer !== null) return
  activePollTimer = setTimeout(() => {
    activePollTimer = null
    void runRefresh()
  }, ACTIVE_POLL_MS)
}

/**
 * Debounce rapid bursts of session events (~200 ms).
 * @param {{ limits?: boolean, delayMs?: number }} [opts]
 */
function scheduleRefresh(opts = {}) {
  if (opts.limits) pendingLimitsRefresh = true
  if (refreshTimer !== null) {
    clearTimeout(refreshTimer)
    refreshTimer = null
  }
  const delay = typeof opts.delayMs === 'number' ? opts.delayMs : REFRESH_DEBOUNCE_MS
  refreshTimer = setTimeout(() => {
    refreshTimer = null
    void runRefresh()
  }, delay)
}

/**
 * Gentle setTimeout chain for cached quota polling (never uses setInterval).
 */
function scheduleLimitsPoll() {
  if (limitsTimer !== null) {
    clearTimeout(limitsTimer)
    limitsTimer = null
  }
  limitsTimer = setTimeout(() => {
    limitsTimer = null
    void (async () => {
      await runRefresh({ limits: true })
      scheduleLimitsPoll()
    })()
  }, LIMITS_POLL_MS)
}

// ---- Listener Startup ----------------------------------------------------------------------------

/**
 * Start or ensure Kettu's loopback HTTP listener is running. NEVER logs or persists `listener.url`.
 * @returns {Promise<void>}
 */
function ensureListener() {
  if (listenerState === 'listening') return Promise.resolve()
  if (listenerPromise) return listenerPromise
  listenerPromise = (async () => {
    try {
      const listener = await kettu.call('network.listen', { name: LISTENER_NAME })
      listenerState = 'listening'
      listenerPort = typeof listener?.port === 'number' ? listener.port : null
      listenerError = null
      updateStatusLine()
    } catch (err) {
      listenerState = 'error'
      listenerPort = null
      listenerError = safeText(err, 80)
      console.error('smooth-u-bridge: failed to start listener:', listenerError)
      updateStatusLine()
    } finally {
      listenerPromise = null
    }
  })()
  return listenerPromise
}

// ---- HTTP Handlers -------------------------------------------------------------------------------

/**
 * @param {number} status
 * @param {unknown} payload
 * @param {Record<string, string>} [extraHeaders]
 */
function jsonResponse(status, payload, extraHeaders = {}) {
  return {
    status,
    headers: {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'no-store',
      ...extraHeaders,
    },
    body: JSON.stringify(payload),
  }
}

/**
 * Match HTTP `If-None-Match` header against `"<rev>"`.
 * @param {string | undefined} header
 * @param {number} currentRev
 * @returns {boolean}
 */
function etagMatches(header, currentRev) {
  if (typeof header !== 'string' || header.trim() === '') return false
  const target = `"${currentRev}"`
  const bare = String(currentRev)
  const parts = header.split(',')
  for (const part of parts) {
    const token = part.trim().replace(/^W\//i, '')
    if (token === '*' || token === target || token === bare) return true
  }
  return false
}

/**
 * Parse `?since=<rev>` strictly as a non-negative integer.
 * @param {string | undefined} raw
 * @returns {number | null}
 */
function parseSince(raw) {
  if (typeof raw !== 'string' || !/^\d+$/.test(raw)) return null
  const value = Number(raw)
  return Number.isSafeInteger(value) ? value : null
}

/**
 * Read request body text, handling either inline `body` or chunked `bodyHandle`.
 * @param {any} req
 * @returns {Promise<string | null>}
 */
async function readRequestBody(req) {
  if (typeof req?.body === 'string') {
    return req.body.length > MAX_BODY_BYTES ? null : req.body
  }
  if (typeof req?.bodyHandle === 'string') {
    let total = ''
    for (;;) {
      const part = await kettu.call('network.read', req.bodyHandle, { encoding: 'text' })
      if (typeof part?.data === 'string') {
        total += part.data
        if (total.length > MAX_BODY_BYTES) {
          kettu.call('network.close', req.bodyHandle).catch(() => undefined)
          return null
        }
      }
      if (part?.done) break
    }
    return total
  }
  return ''
}

/**
 * Handle `POST /answer` with strict validation and atomic de-duplication before host call.
 * @param {any} req
 */
async function handleAnswer(req) {
  if (req.method !== 'POST') {
    return jsonResponse(405, { ok: false, error: 'Method not allowed' }, { allow: 'POST' })
  }

  let rawBody
  try {
    rawBody = await readRequestBody(req)
  } catch {
    return jsonResponse(400, { ok: false, error: 'Failed to read request body' })
  }
  if (rawBody === null) {
    return jsonResponse(400, { ok: false, error: 'Request body too large' })
  }

  /** @type {unknown} */
  let parsed
  try {
    parsed = JSON.parse(rawBody)
  } catch {
    return jsonResponse(400, { ok: false, error: 'Invalid JSON payload' })
  }

  if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
    return jsonResponse(400, { ok: false, error: 'Payload must be a JSON object' })
  }

  const obj = /** @type {Record<string, unknown>} */ (parsed)
  const requestId = typeof obj.request === 'string' ? obj.request.trim() : ''
  const decision = obj.decision

  if (!requestId || requestId.length > 200) {
    return jsonResponse(400, { ok: false, error: 'Invalid request id' })
  }
  if (decision !== 'allow_once' && decision !== 'deny') {
    return jsonResponse(400, { ok: false, error: 'Decision must be allow_once or deny' })
  }

  prunePendingRequests(Date.now())

  if (inFlightAnswers.has(requestId) || answeredIds.has(requestId)) {
    return jsonResponse(409, { ok: false, error: 'Request already answered' })
  }
  if (!pendingRequests.has(requestId)) {
    return jsonResponse(404, { ok: false, error: 'Unknown or stale request' })
  }

  // Atomically claim and remove the pending request before awaiting host IPC to block double-answers.
  pendingRequests.delete(requestId)
  inFlightAnswers.add(requestId)
  commitState()

  try {
    await kettu.call('requests.answer', {
      request: requestId,
      decision,
      from: ANSWER_FROM,
    })
    rememberAnswered(requestId)
    canAnswer = true
    commitState()
    return jsonResponse(200, { ok: true, request: requestId, decision })
  } catch (err) {
    const msg = safeText(err, 200).toLowerCase()
    if (
      msg.includes('permission') ||
      msg.includes('no longer sends') ||
      msg.includes('requests.answer') ||
      msg.includes('disabled')
    ) {
      canAnswer = false
      commitState()
      return jsonResponse(409, {
        ok: false,
        error: 'Permission answering is disabled or missing permission',
      })
    }
    if (
      msg.includes('no longer waits') ||
      msg.includes('already') ||
      msg.includes('expired') ||
      msg.includes('not waiting')
    ) {
      rememberAnswered(requestId)
      commitState()
      return jsonResponse(409, { ok: false, error: 'Request is no longer waiting' })
    }
    console.warn('smooth-u-bridge: requests.answer failed:', safeText(err, 120))
    return jsonResponse(500, { ok: false, error: 'Host error answering request' })
  } finally {
    inFlightAnswers.delete(requestId)
  }
}

/**
 * Handle all incoming requests to Kettu's loopback HTTP listener.
 * @param {any} req
 */
async function handleHttpRequest(req) {
  const path = typeof req?.path === 'string' ? req.path : '/'
  const method = typeof req?.method === 'string' ? req.method.toUpperCase() : 'GET'

  if (path === '/health') {
    if (method !== 'GET') {
      return jsonResponse(405, { ok: false, error: 'Method not allowed' }, { allow: 'GET' })
    }
    return jsonResponse(200, {
      ok: true,
      version: PROTOCOL_VERSION,
      rev: currentState.rev,
      canAnswer,
    })
  }

  if (path === '/state') {
    if (method !== 'GET') {
      return jsonResponse(405, { ok: false, error: 'Method not allowed' }, { allow: 'GET' })
    }
    if (initialRefreshPromise) await initialRefreshPromise
    const headers = req?.headers ?? {}
    const query = req?.query ?? {}
    const since = parseSince(query.since)
    const etag = `"${currentState.rev}"`
    if (etagMatches(headers['if-none-match'], currentState.rev) || (since !== null && since === currentState.rev)) {
      return {
        status: 304,
        headers: {
          etag,
          'cache-control': 'no-store',
        },
        body: null,
      }
    }
    return {
      status: 200,
      headers: {
        'content-type': 'application/json; charset=utf-8',
        etag,
        'cache-control': 'no-store',
      },
      body: currentStateJson,
    }
  }

  if (path === '/events') {
    if (method !== 'GET') {
      return jsonResponse(405, { ok: false, error: 'Method not allowed' }, { allow: 'GET' })
    }
    if (initialRefreshPromise) await initialRefreshPromise
    while (sseClients.size >= MAX_SSE_CLIENTS) {
      const oldest = sseClients.values().next().value
      if (oldest === undefined) break
      closeSseClient(oldest)
    }
    if (typeof req?.id === 'string') {
      sseClients.add(req.id)
    }
    return {
      status: 200,
      headers: {
        'content-type': 'text/event-stream; charset=utf-8',
        'cache-control': 'no-store',
        'x-accel-buffering': 'no',
      },
      body: formatSseState(currentState.rev, currentStateJson),
      more: true,
    }
  }

  if (path === '/answer') {
    return handleAnswer(req)
  }

  return jsonResponse(404, { ok: false, error: 'Not found' })
}

// ---- Status View ---------------------------------------------------------------------------------

/**
 * Render the inline status and setup page in English or Simplified Chinese.
 * NEVER displays or exposes the secret listener URL.
 * @param {any} request
 */
function renderStatusView(request) {
  const isZh = typeof request?.locale === 'string' && request.locale.toLowerCase().startsWith('zh')
  prunePendingRequests(Date.now())

  /** @type {'success' | 'warning' | 'danger'} */
  const stateTone =
    listenerState === 'listening' ? 'success' : listenerState === 'starting' ? 'warning' : 'danger'
  const stateLabel = isZh
    ? listenerState === 'listening'
      ? '运行中'
      : listenerState === 'starting'
        ? '启动中'
        : '异常'
    : listenerState === 'listening'
      ? 'Listening'
      : listenerState === 'starting'
        ? 'Starting'
        : 'Error'

  const noticesLabel = permissionNoticeObserved
    ? isZh
      ? '已收到权限通知'
      : 'Active (permission notice received)'
    : noticeObserved
      ? isZh
        ? '已收到渠道通知'
        : 'Channel active (no permission notice yet)'
      : isZh
        ? '尚未收到（请在插件页开启）'
        : 'Not yet observed (enable on plugin page)'

  const canAnswerLabel = canAnswer
    ? isZh
      ? '已就绪'
      : 'Ready'
    : isZh
      ? '已禁用或缺少权限'
      : 'Disabled or missing permission'

  const activeCount = cachedSessions.filter(isActiveSession).length
  const blocks = [
    {
      type: 'heading',
      level: 1,
      text: isZh ? 'Smooth U 桥接' : 'Smooth U Bridge',
      description: isZh
        ? '通过 Kettu 本地回环 HTTP 服务向 Smooth U 提供实时会话状态、缓存配额与可选审批。'
        : 'Streams live Kettu session summaries, cached quota limits, and optional approvals to Smooth U over loopback HTTP.',
      icon: 'globe',
      badges: [{ text: stateLabel, tone: stateTone }],
    },
    {
      type: 'notice',
      tone: listenerState === 'error' ? 'danger' : 'info',
      title: isZh ? '请从「接收请求」区域复制密钥地址' : 'Copy your bridge address from Receiving requests',
      text:
        listenerState === 'error'
          ? isZh
            ? `监听启动失败：${listenerError ?? '未知错误'}`
            : `Listener failed to start: ${listenerError ?? 'unknown error'}`
          : isZh
            ? '出于安全考虑，本页面不会显示或记录完整密钥 URL。请在当前插件页面下方的「接收请求」区域复制地址。'
            : 'For security, this page never displays or logs the secret URL. Copy it from the Receiving requests section on this plugin page.',
    },
    {
      type: 'stats',
      items: [
        { label: isZh ? '运行/等待中' : 'Active', value: activeCount },
        { label: isZh ? '待处理审批' : 'Pending Approvals', value: pendingRequests.size },
        { label: isZh ? '配额账号' : 'Limit Accounts', value: cachedLimits.accounts.length },
        { label: isZh ? '状态修订号' : 'Revision', value: currentState.rev },
      ],
    },
    {
      type: 'fields',
      title: isZh ? '桥接状态' : 'Bridge Status',
      items: [
        { label: isZh ? '监听状态' : 'Listener', value: stateLabel, tone: stateTone },
        {
          label: isZh ? '本地端口' : 'Loopback Port',
          value: listenerPort !== null ? String(listenerPort) : '—',
          mono: true,
        },
        {
          label: isZh ? '已同步会话' : 'Synced Sessions',
          value: String(cachedSessions.length),
        },
        {
          label: isZh ? '权限审批回复' : 'Approval Answering',
          value: canAnswerLabel,
          tone: canAnswer ? 'success' : 'warning',
        },
        {
          label: isZh ? '审批通知渠道' : 'Approval Notices',
          value: noticesLabel,
          tone: permissionNoticeObserved ? 'success' : 'neutral',
        },
        {
          label: isZh ? 'SSE 订阅连接' : 'SSE Subscribers',
          value: String(sseClients.size),
        },
        {
          label: isZh ? '协议版本' : 'Protocol',
          value: `BridgeState v${PROTOCOL_VERSION}`,
          mono: true,
        },
      ],
    },
    {
      type: 'heading',
      level: 2,
      text: isZh ? '配置步骤' : 'Setup Steps',
    },
    {
      type: 'text',
      text: isZh
        ? [
            '1. 在本插件页面下方的 **接收请求** 区域复制回环地址（仅限本机 `127.0.0.1`），保持「允许局域网访问」关闭。',
            '2. 打开 Smooth U 的 **设置 → 提醒 → Kettu → 桥接地址**，粘贴该地址。',
            '3. 如需在 Smooth U 任务栏直接允许/拒绝权限，请在本插件页开启 **Smooth U 审批** 渠道的权限通知开关。',
            '4. 若桥接地址留空或不可达，Smooth U 会自动回退读取 Kettu 的只读 `island-snapshot.json`。',
          ].join('\n')
        : [
            '1. Copy the loopback address from **Receiving requests** below on this plugin page (`127.0.0.1` only), keeping LAN access disabled.',
            '2. Paste it into **Smooth U → Settings → Alerts → Kettu → Bridge address**.',
            '3. To approve or deny plain permission requests from the taskbar, enable permission notices for the **Smooth U Approvals** channel on this plugin page.',
            '4. If the bridge address is empty or unreachable, Smooth U automatically falls back to Kettu’s read-only `island-snapshot.json`.',
          ].join('\n'),
    },
  ]

  return { blocks }
}

// ---- Top-Level Event Subscriptions ---------------------------------------------------------------

const SESSION_EVENTS = [
  'session.created',
  'session.started',
  'session.activityChanged',
  'session.renamed',
  'session.toolFinished',
  'session.needsUser',
  'session.archived',
  'session.unarchived',
  'session.pullRequestChanged',
  'session.closed',
  'session.stopped',
  'session.deleted',
  'session.stateChanged',
]

for (const eventName of SESSION_EVENTS) {
  kettu.on(eventName, (payload) => {
    const s = payload?.session
    if (s && typeof s.id === 'string' && (s.state === 'running' || s.state === 'starting')) {
      lastTurnOverrides.delete(s.id)
    }
    scheduleRefresh()
  })
}

kettu.on('session.turnEnded', (payload) => {
  const s = payload?.session
  if (s && typeof s.id === 'string') {
    const endedAt =
      typeof s.lastTurn?.endedAt === 'number' && Number.isFinite(s.lastTurn.endedAt)
        ? s.lastTurn.endedAt
        : Date.now()
    lastTurnOverrides.set(s.id, {
      outcome: normalizeOutcome(payload?.outcome),
      endedAt,
    })
  }
  scheduleRefresh({ limits: true })
})

kettu.on('channel.notice', (notice) => {
  if (!notice || (notice.channel && notice.channel !== CHANNEL_ID)) return
  const now = Date.now()
  noticeObserved = true

  if (notice.kind !== 'permission') return
  permissionNoticeObserved = true
  const req = notice.request
  if (!req || typeof req.id !== 'string' || req.id.trim() === '') return
  if (answeredIds.has(req.id) || inFlightAnswers.has(req.id)) return

  pendingRequests.set(req.id, {
    id: req.id,
    title: clip(notice.title, 200) || 'Permission request',
    kind: typeof req.kind === 'string' ? req.kind : 'other',
    tool: typeof req.tool === 'string' ? req.tool : 'Tool',
    command: typeof req.command === 'string' ? req.command : null,
    paths: Array.isArray(req.paths)
      ? req.paths.filter((/** @type {any} */ p) => typeof p === 'string').slice(0, 20)
      : [],
    receivedAt: now,
  })
  prunePendingRequests(now)
  commitState()
})

kettu.on('background.wake', async () => {
  await ensureListener()
  await runRefresh({ limits: true })
  if (sseClients.size > 0) {
    broadcastSse(': ping\n\n')
  }
})

kettu.on('network.request', (req) => handleHttpRequest(req))

kettu.on('view.data', (request) => {
  if (request?.view && request.view !== STATUS_VIEW_ID) return
  return renderStatusView(request)
})

// ---- Startup -------------------------------------------------------------------------------------

void ensureListener()
initialRefreshPromise = runRefresh({ limits: true, initial: true }).finally(() => {
  initialRefreshPromise = null
})
scheduleLimitsPoll()
