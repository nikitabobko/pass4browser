const HOST_NAME = 'pass4browser'
const PROTOCOL_VERSION = 6
const FILL_MENU = 'fill'
const INSTALL_HINT = 'Is the native host installed? Run `pass4browser install`.'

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
chrome.contextMenus.onClicked.addListener((info, tab) => open(tab))

async function open(tab) {
  try {
    const page = await detectPage(tab.id)
    startOrFocus(tab.id, page)
  } catch {
    // Pages that extensions can't script, like the browser's own pages, still get the window for copying
    const url = tab.url ? new URL(tab.url) : undefined
    startOrFocus(tab.id, { origin: url?.origin ?? 'null', hostname: url?.hostname ?? '', fields: [] })
  }
}

chrome.runtime.onMessage.addListener((message, sender) => {
  const session = sessions.get(sender.tab?.id)
  if (session && message.pageChanged) postPage(session, message.pageChanged, false)
})

chrome.tabs.onUpdated.addListener((tabId, { status }) => {
  const session = sessions.get(tabId)
  if (!session) return
  if (status === 'loading') session.navigated = true
  if (status !== 'complete' || !session.navigated) return
  session.navigated = false
  detectPage(tabId)
    .then(page => {
      if (sessions.get(tabId) !== session) return
      postPage(session, page, false)
      return watchPage(tabId)
    })
    .catch(() => {})
})

chrome.tabs.onRemoved.addListener(tabId => {
  const session = sessions.get(tabId)
  if (session) endSession(tabId, session)
})

function watchPage(tabId) {
  return chrome.scripting.executeScript({ target: { tabId }, func: () => globalThis.pass4browser.watch() })
}

function unwatchPage(tabId) {
  chrome.scripting.executeScript({ target: { tabId }, func: () => globalThis.pass4browser?.unwatch() }).catch(() => {})
}

async function detectPage(tabId) {
  const target = { tabId }
  await chrome.scripting.executeScript({ target, files: ['page.js'] })
  const [{ result }] = await chrome.scripting.executeScript({ target, func: () => globalThis.pass4browser.detect() })
  return result
}

function startOrFocus(tabId, page) {
  const existing = sessions.get(tabId)
  if (existing) {
    postPage(existing, page, true)
  } else {
    connect(tabId).port.postMessage({ _msg: 'start', v: PROTOCOL_VERSION, page })
  }
  watchPage(tabId).catch(() => {})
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
  unwatchPage(tabId)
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
      const result = await fillPage(tabId, origin, field, value)
      if (sessions.get(tabId) !== session) return
      session.port.postMessage({ _msg: 'fill_result', ...result })
    }
  }
}

async function fillPage(tabId, origin, field, value) {
  const target = { tabId }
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
