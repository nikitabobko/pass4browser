const HOST_NAME = 'pass4browser'
const PROTOCOL_VERSION = 6
const ALL_URLS = { origins: ['<all_urls>'] }
const FILL_MENU = 'fill'
const INSTALL_HINT = 'Is the native host installed? Run `pass4browser install`.'
const NO_ACCESS = "Access to all sites is turned off. Allow it in the extension's settings."
const FRAME_PRIORITY = ['password', 'otp', 'login']

const sessions = new Map()

chrome.runtime.onInstalled.addListener(setUp)
chrome.runtime.onStartup.addListener(setUp)

async function setUp() {
  await chrome.contextMenus.removeAll()
  chrome.contextMenus.create({
    id: FILL_MENU,
    title: 'Fill from pass4browser',
    contexts: ['page', 'frame', 'selection', 'link', 'editable', 'image', 'video', 'audio'],
  })
}

chrome.action.onClicked.addListener(open)

async function open(tab) {
  // Called before any await, because permissions.request needs the user gesture of the click.
  // It doesn't prompt when the access is granted
  const granted = await chrome.permissions.request(ALL_URLS).catch(() => chrome.permissions.contains(ALL_URLS))
  if (!granted) {
    showError(tab.id, NO_ACCESS)
    return
  }
  try {
    const detected = await detectBestFrame(tab.id)
    startOrFocus(tab.id, detected.frameId, detected.result)
  } catch {
    // Pages that extensions can't script, like the browser's own pages, still get the window for copying
    const url = tab.url ? new URL(tab.url) : undefined
    startOrFocus(tab.id, 0, { origin: url?.origin ?? 'null', hostname: url?.hostname ?? '', fields: [] })
  }
}

chrome.contextMenus.onClicked.addListener((info, tab) => open(tab))

chrome.runtime.onMessage.addListener((message, sender) => {
  const tabId = sender.tab?.id
  if (tabId === undefined) return
  if (message.trigger === 'field_icon') {
    startOrFocus(tabId, sender.frameId, message.page)
  } else if (message.pageChanged) {
    const session = sessions.get(tabId)
    if (session?.frameId === sender.frameId) {
      postPage(session, message.pageChanged, false)
    }
  }
})

chrome.tabs.onUpdated.addListener((tabId, { status }) => {
  const session = sessions.get(tabId)
  if (!session) return
  if (status === 'loading') session.navigated = true
  if (status !== 'complete' || !session.navigated) return
  session.navigated = false
  detectBestFrame(tabId)
    .then(({ frameId, result }) => {
      if (sessions.get(tabId) !== session) return
      session.frameId = frameId
      postPage(session, result, false)
      return watchFrame(tabId, frameId)
    })
    .catch(() => {})
})

chrome.tabs.onRemoved.addListener(tabId => {
  const session = sessions.get(tabId)
  if (session) endSession(tabId, session)
})

async function detectBestFrame(tabId) {
  const results = await detectIn({ tabId, allFrames: true })
  const topOrigin = results.find(({ frameId }) => frameId === 0)?.result?.origin
  const rank = ({ frameId, result }) => {
    const kind = FRAME_PRIORITY.findIndex(kind => result.fields.includes(kind))
    const group = kind < 0 ? 2 : result.origin === topOrigin ? 0 : 1
    return (group * FRAME_PRIORITY.length + Math.max(kind, 0)) * 2 + (frameId === 0 ? 0 : 1)
  }
  return results.filter(({ result }) => result).reduce((best, result) => rank(result) < rank(best) ? result : best)
}

function watchFrame(tabId, frameId) {
  return chrome.scripting.executeScript({
    target: { tabId, frameIds: [frameId] },
    func: () => globalThis.pass4browser.watch(),
  })
}

function unwatchFrame(tabId, frameId) {
  chrome.scripting.executeScript({
    target: { tabId, frameIds: [frameId] },
    func: () => globalThis.pass4browser?.unwatch(),
  }).catch(() => {})
}

async function detectIn(target) {
  await chrome.scripting.executeScript({ target, files: ['page.js'] })
  return chrome.scripting.executeScript({ target, func: () => globalThis.pass4browser.detect(null) })
}

function startOrFocus(tabId, frameId, page) {
  const existing = sessions.get(tabId)
  const session = existing ?? connect(tabId)
  if (existing && existing.frameId !== frameId) unwatchFrame(tabId, existing.frameId)
  session.frameId = frameId
  if (existing) {
    postPage(session, page, true)
  } else {
    session.port.postMessage({ _msg: 'start', v: PROTOCOL_VERSION, page })
  }
  watchFrame(tabId, frameId).catch(() => {})
}

function connect(tabId) {
  const session = { port: chrome.runtime.connectNative(HOST_NAME), ready: false }
  sessions.set(tabId, session)
  session.port.onMessage.addListener(message => onHostMessage(tabId, session, message))
  session.port.onDisconnect.addListener(port => {
    endSession(tabId, session)
    if (session.ready) return
    const reason = port.error?.message ?? chrome.runtime.lastError?.message ?? 'The native host exited.'
    showError(tabId, `${reason} ${INSTALL_HINT}`)
  })
  return session
}

function endSession(tabId, session) {
  session.port.disconnect()
  unwatchFrame(tabId, session.frameId)
  if (sessions.get(tabId) === session) sessions.delete(tabId)
}

function postPage(session, page, focus) {
  session.port.postMessage({ _msg: 'page', page, focus })
}

async function onHostMessage(tabId, session, message) {
  switch (message._msg) {
    case 'ready':
      if (message.v !== PROTOCOL_VERSION) {
        endSession(tabId, session)
        showError(tabId, `The native host speaks protocol version ${message.v}, the extension speaks ${PROTOCOL_VERSION}`)
        return
      }
      session.ready = true
      clearError(tabId)
      return
    case 'fill': {
      const { origin, field, value } = message
      const result = await fillFrame(tabId, session.frameId, origin, field, value)
      if (sessions.get(tabId) !== session) return
      session.port.postMessage({ _msg: 'fill_result', ...result })
    }
  }
}

async function fillFrame(tabId, frameId, origin, field, value) {
  const target = { tabId, frameIds: [frameId] }
  try {
    await chrome.scripting.executeScript({ target, files: ['page.js'] })
  } catch (error) {
    return { outcome: 'failed', error_msg: `Lost access to the page (${error.message}). Click the pass4browser button again.` }
  }
  try {
    const [{ result }] = await chrome.scripting.executeScript({
      target,
      func: (origin, field, value) => globalThis.pass4browser.fill(origin, field, value),
      args: [origin, field, value],
    })
    return result
  } catch (error) {
    return { outcome: 'failed', error_msg: error.message }
  }
}

function showError(tabId, message) {
  chrome.action.setBadgeText({ tabId, text: '!' }).catch(() => {})
  chrome.action.setBadgeBackgroundColor({ tabId, color: '#b3261e' }).catch(() => {})
  chrome.action.setTitle({ tabId, title: `pass4browser: ${message}` }).catch(() => {})
}

function clearError(tabId) {
  chrome.action.setBadgeText({ tabId, text: '' }).catch(() => {})
  chrome.action.setTitle({ tabId, title: chrome.runtime.getManifest().name }).catch(() => {})
}
