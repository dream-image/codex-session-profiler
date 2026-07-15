import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { existsSync, mkdtempSync, rm } from 'node:fs'
import { get } from 'node:http'
import { connect } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

assert.equal(process.versions.node, '20.20.2')

const repoRoot = new URL('..', import.meta.url).pathname.replace(/\/$/, '')
const frontendRoot = join(repoRoot, 'frontend')
const chromeCandidates = [
  process.env.CHROME_BIN,
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/Applications/Chromium.app/Contents/MacOS/Chromium',
  'chromium',
  'google-chrome',
].filter(Boolean)
const sleep = (delay) => new Promise((resolve) => setTimeout(resolve, delay))
const removeDirectory = (path) => new Promise((resolve) => rm(
  path,
  { recursive: true, force: true, maxRetries: 10, retryDelay: 200 },
  () => resolve(),
))

const scan = {
  state: 'scanning',
  generation: 3,
  progress: { examined: 2, discovered: 2 },
}

const warningKinds = [
  ['unknown_event', '未知事件'],
  ['parse_failure', '格式解析失败'],
  ['cursor_rebuild', '游标重建'],
  ['clock_anomaly', '时钟异常'],
  ['source_unreadable', '来源不可读'],
  ['source_missing', '来源消失'],
]

const health = (status, lag, warningKind = null) => ({
  status,
  enabled: status !== 'offline',
  readable: status !== 'offline',
  lag,
  warningCount: warningKind === null ? 0 : 1,
  warnings: warningKinds.map(([kind, label]) => ({
    kind,
    label,
    count: kind === warningKind ? 1 : 0,
  })),
  partialReason: warningKind === null ? null : {
    kind: warningKind,
    label: warningKinds.find(([kind]) => kind === warningKind)[1],
  },
  lastEventAt: 1720958400000,
  lastObservedAt: 1720958400100,
  lastCommittedAt: 1720958400100,
  observationState: status === 'offline' ? 'missing' : 'reconcile',
  observationSequence: 3,
})

const sessionsFor = (sessionHealth) => [
  {
    recordId: 'record-one',
    shortId: 'a1b2c3d4',
    displayTitle: 'Safe first title',
    hasExplicitTitle: true,
    createdAt: 1720958400000,
    updatedAt: 1720958400100,
    archived: false,
    health: sessionHealth,
  },
  {
    recordId: 'record-two',
    shortId: 'e5f6a7b8',
    displayTitle: 'Safe second title',
    hasExplicitTitle: false,
    createdAt: 1720958300000,
    updatedAt: 1720958390100,
    archived: false,
    health: sessionHealth,
  },
]

const snapshot = (revision, status, lag, warningKind = null) => {
  const sourceHealth = health(status, lag, warningKind)
  return {
    revision,
    serverInstanceId: 'browser-smoke',
    resolvedCodexHome: '/safe/codex-home',
    scan,
    rollout: sourceHealth,
    sessions: sessionsFor(sourceHealth),
    ignored: [],
    mutationToken: 'safe-token',
  }
}

const snapshots = [
  snapshot(1, 'collecting', { kind: 'reliable', lagMs: 8 }),
  snapshot(2, 'active', {
    kind: 'unknown',
    reason: 'clock_anomaly',
    label: '时钟异常',
    display: '采集延迟：unknown（时钟异常）',
  }, 'clock_anomaly'),
  snapshot(3, 'idle', {
    kind: 'unknown',
    reason: 'source_unreadable',
    label: '来源不可读',
    display: '采集延迟：unknown（来源不可读）',
  }, 'source_unreadable'),
  snapshot(4, 'completed', { kind: 'reliable', lagMs: 12 }),
  snapshot(5, 'partial', {
    kind: 'unknown',
    reason: 'source_missing',
    label: '来源消失',
    display: '采集延迟：unknown（来源消失）',
  }, 'source_missing'),
  snapshot(6, 'offline', {
    kind: 'unknown',
    reason: 'source_missing',
    label: '来源消失',
    display: '采集延迟：unknown（来源消失）',
  }, 'source_missing'),
]
const recoverySnapshot = snapshot(7, 'active', { kind: 'reliable', lagMs: 4 })
const analysis = {
  schemaVersion: 1,
  revision: 1,
  activityStartAt: 1720958400000,
  activityEndAt: 1720958401200,
  activityDurationMs: 1200,
  bottleneck: 'api_request',
  summary: [
    { stage: 'thinking', durationMs: 100, shareMillis: 83 },
    { stage: 'api_request', durationMs: 600, shareMillis: 500 },
    { stage: 'tool_call', durationMs: 300, shareMillis: 250 },
    { stage: 'waiting', durationMs: 100, shareMillis: 83 },
    { stage: 'output', durationMs: 100, shareMillis: 83 },
  ],
  segments: [
    { stage: 'thinking', startAt: 1720958400000, endAt: 1720958400100, durationMs: 100, evidence: 'derived', source: 'rollout' },
    { stage: 'api_request', startAt: 1720958400100, endAt: 1720958400700, durationMs: 600, evidence: 'exact', source: 'otlp' },
    { stage: 'tool_call', startAt: 1720958400700, endAt: 1720958401000, durationMs: 300, evidence: 'exact', source: 'otlp' },
    { stage: 'waiting', startAt: 1720958401000, endAt: 1720958401100, durationMs: 100, evidence: 'unknown', source: 'analysis' },
    { stage: 'output', startAt: 1720958401100, endAt: 1720958401200, durationMs: 100, evidence: 'derived', source: 'rollout' },
  ],
}
const otlpStatus = {
  endpoint: 'http://127.0.0.1:4767/v1/logs',
  enabled: true,
  configured: true,
  status: 'active',
  receivedBatches: 2,
  receivedRecords: 3,
  matchedRecords: 2,
  unmatchedRecords: 1,
  ambiguousRecords: 0,
  rejectedBatches: 1,
  lastReceivedAt: 1720958400200,
  lastLagMs: 12,
}

class CdpSocket {
  constructor(url) {
    const parsed = new URL(url)
    this.socket = connect(Number(parsed.port), parsed.hostname)
    this.buffer = Buffer.alloc(0)
    this.pending = new Map()
    this.nextId = 1
    this.ready = new Promise((resolve, reject) => {
      this.socket.once('connect', () => {
        const key = randomBytes(16).toString('base64')
        this.socket.write([
          `GET ${parsed.pathname} HTTP/1.1`,
          `Host: ${parsed.host}`,
          'Upgrade: websocket',
          'Connection: Upgrade',
          `Sec-WebSocket-Key: ${key}`,
          'Sec-WebSocket-Version: 13',
          '',
          '',
        ].join('\r\n'))
      })
      this.socket.once('error', reject)
      this.resolveHandshake = resolve
    })
    this.handshaken = false
    this.socket.on('data', (chunk) => this.receive(chunk))
    this.socket.on('error', (error) => {
      for (const { reject } of this.pending.values()) reject(error)
      this.pending.clear()
    })
  }

  receive(chunk) {
    this.buffer = Buffer.concat([this.buffer, chunk])
    if (!this.handshaken) {
      const boundary = this.buffer.indexOf('\r\n\r\n')
      if (boundary < 0) return
      this.buffer = this.buffer.subarray(boundary + 4)
      this.handshaken = true
      this.resolveHandshake()
    }
    while (this.buffer.length >= 2) {
      const first = this.buffer[0]
      const second = this.buffer[1]
      let length = second & 0x7f
      let offset = 2
      if (length === 126) {
        if (this.buffer.length < 4) return
        length = this.buffer.readUInt16BE(2)
        offset = 4
      } else if (length === 127) {
        if (this.buffer.length < 10) return
        length = Number(this.buffer.readBigUInt64BE(2))
        offset = 10
      }
      const masked = Boolean(second & 0x80)
      const frameLength = offset + (masked ? 4 : 0) + length
      if (this.buffer.length < frameLength) return
      let payloadStart = offset
      let mask
      if (masked) {
        mask = this.buffer.subarray(payloadStart, payloadStart + 4)
        payloadStart += 4
      }
      const payload = Buffer.from(this.buffer.subarray(payloadStart, payloadStart + length))
      if (mask) for (let index = 0; index < payload.length; index += 1) payload[index] ^= mask[index % 4]
      this.buffer = this.buffer.subarray(frameLength)
      if ((first & 0x0f) === 1) this.message(JSON.parse(payload.toString()))
    }
  }

  message(value) {
    if (value.id === undefined) return
    const pending = this.pending.get(value.id)
    if (!pending) return
    this.pending.delete(value.id)
    if (value.error) pending.reject(new Error(JSON.stringify(value.error)))
    else pending.resolve(value.result)
  }

  async send(method, params = {}) {
    await this.ready
    const id = this.nextId++
    const payload = Buffer.from(JSON.stringify({ id, method, params }))
    const header = [0x81]
    if (payload.length < 126) header.push(0x80 | payload.length)
    else if (payload.length <= 0xffff) {
      header.push(0x80 | 126)
      const length = Buffer.alloc(2)
      length.writeUInt16BE(payload.length)
      header.push(...length)
    } else {
      header.push(0x80 | 127)
      const length = Buffer.alloc(8)
      length.writeBigUInt64BE(BigInt(payload.length))
      header.push(...length)
    }
    const mask = randomBytes(4)
    const maskedPayload = Buffer.from(payload)
    for (let index = 0; index < maskedPayload.length; index += 1) maskedPayload[index] ^= mask[index % 4]
    this.socket.write(Buffer.concat([Buffer.from(header), mask, maskedPayload]))
    return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }))
  }

  close() {
    this.socket.destroy()
  }
}

const waitForHttp = (url, timeoutMs = 15_000) => new Promise((resolve, reject) => {
  const deadline = Date.now() + timeoutMs
  const attempt = () => {
    get(url, (response) => {
      response.resume()
      if (response.statusCode === 200) return resolve()
      retry()
    }).on('error', retry)
  }
  const retry = () => {
    if (Date.now() >= deadline) reject(new Error(`timeout: ${url}`))
    else setTimeout(attempt, 100)
  }
  attempt()
})

const json = async (url) => new Promise((resolve, reject) => {
  get(url, (response) => {
    const chunks = []
    response.on('data', (chunk) => chunks.push(chunk))
    response.on('end', () => resolve(JSON.parse(Buffer.concat(chunks).toString())))
  }).on('error', reject)
})

const evaluate = async (page, expression) => {
  const result = await page.send('Runtime.evaluate', {
    expression,
    returnByValue: true,
    awaitPromise: true,
  })
  if (result.exceptionDetails) throw new Error('browser evaluation failed')
  return result.result?.value
}

const waitFor = async (page, predicate, timeoutMs = 6_000) => {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    if (await evaluate(page, predicate)) return
    await sleep(50)
  }
  throw new Error(`browser condition timed out: ${predicate}`)
}

const spawnPreview = () => {
  const preview = spawn('npm', ['run', 'preview', '--', '--host', '127.0.0.1', '--port', '0'], {
    cwd: frontendRoot,
    stdio: ['ignore', 'pipe', 'pipe'],
  })
  let output = ''
  const read = (chunk) => { output += chunk.toString() }
  preview.stdout.on('data', read)
  preview.stderr.on('data', read)
  const ready = (async () => {
    const deadline = Date.now() + 15_000
    while (Date.now() < deadline) {
      const match = output.match(/http:\/\/127\.0\.0\.1:(\d+)\//)
      if (match) return `http://127.0.0.1:${match[1]}`
      await sleep(50)
    }
    throw new Error(`preview did not start: ${output}`)
  })()
  return { preview, ready }
}

const spawnChrome = async (url) => {
  const userDataDir = mkdtempSync(join(tmpdir(), 'codex-profiler-browser-'))
  let browser = null
  for (const candidate of chromeCandidates) {
    try {
      let output = ''
      browser = spawn(candidate, [
        '--headless=new',
        '--remote-debugging-port=0',
        `--user-data-dir=${userDataDir}`,
        '--no-first-run',
        '--no-default-browser-check',
        '--disable-gpu',
        '--disable-background-networking',
        url,
      ], { stdio: ['ignore', 'ignore', 'pipe'] })
      await new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('Chrome DevTools endpoint timed out')), 10_000)
        browser.stderr.on('data', (chunk) => {
          output += chunk.toString()
          if (output.includes('DevTools listening on ')) {
            clearTimeout(timer)
            resolve()
          }
        })
        browser.once('error', reject)
      })
      const endpoint = output.match(/DevTools listening on (ws:\/\/[^\s]+)/)?.[1]
      assert.ok(endpoint)
      return { browser, userDataDir, endpoint }
    } catch {
      browser?.kill()
      browser = null
    }
  }
  await removeDirectory(userDataDir)
  throw new Error('No supported Chromium browser found')
}

const main = async () => {
  assert.ok(existsSync(join(frontendRoot, 'dist', 'index.html')))
  const { preview, ready } = spawnPreview()
  let browser
  let page
  try {
    const baseUrl = await ready
    await waitForHttp(`${baseUrl}/`)
    const chrome = await spawnChrome(`${baseUrl}/`)
    browser = chrome
    const port = new URL(chrome.endpoint).port
    const targets = await json(`http://127.0.0.1:${port}/json/list`)
    const target = targets.find(({ type }) => type === 'page')
    assert.ok(target)
    page = new CdpSocket(target.webSocketDebuggerUrl)
    const initialQueue = JSON.stringify([snapshots[0]])
    await page.send('Page.enable')
    await page.send('Runtime.enable')
    await page.send('Page.addScriptToEvaluateOnNewDocument', {
      source: `window.__smokeQueue = ${initialQueue}; window.__smokeFailNext = false; const __smokeFetch = window.fetch.bind(window); window.fetch = async (input, init = {}) => { if (String(input).includes('/api/v1/otlp')) return new Response(${JSON.stringify(JSON.stringify(otlpStatus))}, { status: 200, headers: { 'Content-Type': 'application/json' } }); if (String(input).includes('/api/v1/sessions/') && String(input).includes('/analysis')) return new Response(${JSON.stringify(JSON.stringify(analysis))}, { status: 200, headers: { 'Content-Type': 'application/json' } }); if (!String(input).includes('/api/v1/catalog')) return __smokeFetch(input, init); if (window.__smokeFailNext) { window.__smokeFailNext = false; throw new Error('fixture_failure'); } const next = window.__smokeQueue.shift(); if (!next) throw new Error('fixture_exhausted'); return new Response(JSON.stringify(next), { status: 200, headers: { 'Content-Type': 'application/json' } }); };`,
    })
    await page.send('Page.navigate', { url: `${baseUrl}/` })
    await waitFor(page, `document.querySelector('.catalog-panel') !== null`)
    await waitFor(page, `document.querySelector('.rollout-health .health-badge')?.textContent?.includes('采集中')`)

    await evaluate(page, `document.querySelector('[data-record-id="record-two"] .session-select-button').click()`)
    await waitFor(page, `document.querySelector('[data-record-id="record-two"].is-selected .selected-label')?.textContent === '当前 Session'`)
    await waitFor(page, `document.querySelector('.analysis-timeline') !== null`)
    await waitFor(page, `document.querySelector('.analysis-evidence-summary')?.textContent?.includes('OTLP 精确片段 2')`)
    await waitFor(page, `document.querySelector('.otlp-health')?.textContent?.includes('已匹配2')`)
    await waitFor(page, `document.querySelector('.otlp-health')?.textContent?.includes('拒绝批次1')`)
    await waitFor(page, `document.querySelector('.otlp-config')?.textContent?.includes('已自动写入 ~/.codex/config.toml')`)
    await evaluate(page, `document.querySelector('.timeline-controls button:nth-child(2)').click()`)
    await evaluate(page, `document.querySelector('.timeline-controls button:nth-child(3)').click()`)
    await evaluate(page, `document.querySelectorAll('.timeline-segment')[1].click()`)
    await waitFor(page, `document.querySelector('.timeline-selection')?.textContent?.includes('实测')`)
    console.log('timeline: PASS')
    console.log('click: PASS')

    await evaluate(page, `document.querySelector('[data-record-id="record-one"] .session-select-button').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))`)
    await waitFor(page, `document.querySelector('[data-record-id="record-one"].is-selected .selected-label')?.textContent === '当前 Session'`)
    console.log('Enter: PASS')

    await evaluate(page, `document.querySelector('[data-record-id="record-two"] .session-select-button').dispatchEvent(new KeyboardEvent('keydown', { key: ' ', bubbles: true }))`)
    await waitFor(page, `document.querySelector('[data-record-id="record-two"].is-selected .selected-label')?.textContent === '当前 Session'`)
    console.log('Space: PASS')

    for (const [index, expected] of [
      ['活动中', '采集延迟：unknown（时钟异常）'],
      ['空闲', '采集延迟：unknown（来源不可读）'],
      ['已完成', '采集延迟：12 ms'],
      ['部分可用', '采集延迟：unknown（来源消失）'],
      ['离线', '采集延迟：unknown（来源消失）'],
    ].entries()) {
      await evaluate(page, `window.__smokeQueue.push(${JSON.stringify(snapshots[index + 1])})`)
      await waitFor(page, `document.querySelector('.rollout-health .health-badge')?.textContent?.includes(${JSON.stringify(expected[0])})`)
      await waitFor(page, `document.querySelector('.rollout-health')?.textContent?.includes(${JSON.stringify(expected[1])})`)
      await waitFor(page, `document.querySelector('[data-record-id="record-two"].is-selected') !== null`)
    }
    console.log('recordId retention: PASS')

    await evaluate(page, 'window.__smokeFailNext = true')
    await waitFor(page, `document.querySelector('[role="alert"]')?.textContent === '刷新失败，已保留上次已提交数据；正在自动重试。'`)
    await waitFor(page, `document.querySelector('[data-record-id="record-two"].is-selected') !== null`)
    await evaluate(page, `window.__smokeQueue.push(${JSON.stringify(recoverySnapshot)})`)
    await waitFor(page, `document.querySelector('.rollout-health .health-badge')?.textContent?.includes('活动中')`)
    await waitFor(page, `document.querySelector('[data-record-id="record-two"].is-selected') !== null`)
    console.log('recovery: PASS')
    assert.ok((await evaluate(page, 'document.body.innerText')).includes('本地运行'))
    assert.ok((await evaluate(page, 'document.body.innerText')).includes('数据保留在本机'))
    assert.ok((await evaluate(page, 'document.body.innerText')).includes('默认不存储提示词与工具输出正文。'))
    assert.ok((await evaluate(page, 'document.body.innerText')).includes('CODEX_HOME'))
  } finally {
    page?.close()
    if (browser?.browser) {
      const processClosed = new Promise((resolve) => browser.browser.once('close', resolve))
      browser.browser.kill()
      await Promise.race([processClosed, sleep(1_000)])
    }
    if (browser?.userDataDir) {
      await removeDirectory(browser.userDataDir)
    }
    preview.kill()
  }
}

main().catch((error) => {
  console.error(error.message)
  process.exitCode = 1
})
