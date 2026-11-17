const HOST_NAME = 'pass4browser'
const PROTOCOL_VERSION = 2
const ALL_URLS = { origins: ['<all_urls>'] }
const FIELD_ICON_SCRIPT = 'field-icon'
const FIELD_ICON_MENU = 'field-icon'
const FILL_MENU = 'fill'
const INSTALL_HINT = 'Is the native host installed? Run `pass4browser install`.'
const FRAME_PRIORITY = ['password', 'otp', 'login']

const sessions = new Map()

chrome.runtime.onInstalled.addListener(setUp)
chrome.runtime.onStartup.addListener(setUp)
chrome.permissions.onAdded.addListener(syncFieldIcon)
chrome.permissions.onRemoved.addListener(syncFieldIcon)

async function setUp() {
  await chrome.contextMenus.removeAll()
  chrome.contextMenus.create({ id: FILL_MENU, title: 'Fill from pass', contexts: ['editable'] })
  chrome.contextMenus.create({
    id: FIELD_ICON_MENU,
    title: 'Show icon in login fields (requires additional permission)',
    type: 'checkbox',
    contexts: ['action'],
  })
  await syncFieldIcon()
}

async function syncFieldIcon() {
  const granted = await chrome.permissions.contains(ALL_URLS)
  chrome.contextMenus.update(FIELD_ICON_MENU, { checked: granted })
  const registered = await chrome.scripting.getRegisteredContentScripts({ ids: [FIELD_ICON_SCRIPT] })
  if (granted && !registered.length) {
    await chrome.scripting.registerContentScripts([{
      id: FIELD_ICON_SCRIPT,
      js: ['page.js', 'field-icon.js'],
      matches: ['<all_urls>'],
      allFrames: true,
    }])
  } else if (!granted && registered.length) {
    await chrome.scripting.unregisterContentScripts({ ids: [FIELD_ICON_SCRIPT] })
  }
}

chrome.action.onClicked.addListener(async tab => {
  try {
    const detected = await detect(tab.id)
    startOrFocus(tab.id, detected.frameId, detected.result)
  } catch {
    // Pages that extensions can't script, like the browser's own pages, still get the window for copying
    const origin = tab.url ? new URL(tab.url).origin : 'null'
    startOrFocus(tab.id, 0, { origin, fields: [], anchor: null })
  }
})

chrome.contextMenus.onClicked.addListener((info, tab) => {
  if (info.menuItemId === FILL_MENU) {
    detect(tab.id, info.frameId, info.targetElementId ?? null)
      .then(({ frameId, result }) => startOrFocus(tab.id, frameId, result))
      .catch(error => showError(tab.id, error.message))
  } else if (info.menuItemId === FIELD_ICON_MENU) {
    // Called synchronously, because permissions.request needs the user gesture of the click
    const changed = info.checked ? chrome.permissions.request(ALL_URLS) : chrome.permissions.remove(ALL_URLS)
    changed.catch(() => {}).then(syncFieldIcon)
  }
})

chrome.runtime.onMessage.addListener((message, sender) => {
  const tabId = sender.tab?.id
  if (tabId === undefined) return
  if (message.trigger === 'field_icon') {
    startOrFocus(tabId, sender.frameId, message.page)
  } else if (message.pageChanged) {
    const session = sessions.get(tabId)
    if (session?.frameId === sender.frameId) {
      session.port.postMessage({ _msg: 'page', page: message.pageChanged, focus: false })
    }
  }
})

chrome.tabs.onRemoved.addListener(tabId => {
  sessions.get(tabId)?.port.disconnect()
  sessions.delete(tabId)
})

async function detect(tabId, frameId, targetElementId) {
  if (frameId !== undefined) {
    return detectIn({ tabId, frameIds: [frameId] }, targetElementId).then(([result]) => result)
  }
  let results
  if (await chrome.permissions.contains(ALL_URLS)) {
    results = await detectIn({ tabId, allFrames: true }).catch(() => undefined)
  }
  results ??= await detectIn({ tabId })
  const rank = ({ frameId, result }) => {
    const kind = FRAME_PRIORITY.findIndex(kind => result.fields.includes(kind))
    return (kind < 0 ? FRAME_PRIORITY.length : kind) * 2 + (frameId === 0 ? 0 : 1)
  }
  return results.filter(({ result }) => result).reduce((best, result) => rank(result) < rank(best) ? result : best)
}

async function detectIn(target, targetElementId) {
  await chrome.scripting.executeScript({ target, files: ['page.js'] })
  return chrome.scripting.executeScript({
    target,
    func: targetElementId => targetElementId === undefined
      ? globalThis.pass4browser.detect(null)
      : globalThis.pass4browser.detectMenuTarget(targetElementId),
    args: targetElementId === undefined ? [] : [targetElementId],
  })
}

function startOrFocus(tabId, frameId, page) {
  const existing = sessions.get(tabId)
  if (existing) {
    existing.frameId = frameId
    existing.port.postMessage({ _msg: 'page', page, focus: true })
    return
  }
  const session = { port: chrome.runtime.connectNative(HOST_NAME), frameId, ready: false }
  sessions.set(tabId, session)
  session.port.onMessage.addListener(message => onHostMessage(tabId, session, message))
  session.port.onDisconnect.addListener(port => {
    if (sessions.get(tabId) === session) sessions.delete(tabId)
    if (session.ready) return
    const reason = port.error?.message ?? chrome.runtime.lastError?.message ?? 'The native host exited.'
    showError(tabId, session.error ?? `${reason} ${INSTALL_HINT}`)
  })
  session.port.postMessage({ _msg: 'start', v: PROTOCOL_VERSION, page })
}

async function onHostMessage(tabId, session, message) {
  switch (message._msg) {
    case 'ready':
      if (message.v !== PROTOCOL_VERSION) {
        session.port.disconnect()
        sessions.delete(tabId)
        showError(tabId, `The native host speaks protocol version ${message.v}, the extension speaks ${PROTOCOL_VERSION}`)
        return
      }
      session.ready = true
      clearError(tabId)
      return
    case 'error':
      session.error = message.error_msg
      return
    case 'fill': {
      const { id, origin, login, password, otp } = message
      const result = await fill(tabId, session.frameId, origin, { login, password, otp })
      if (sessions.get(tabId) === session) session.port.postMessage({ _msg: 'fill_result', id, ...result })
    }
  }
}

async function fill(tabId, frameId, origin, values) {
  const target = { tabId, frameIds: [frameId] }
  try {
    await chrome.scripting.executeScript({ target, files: ['page.js'] })
  } catch (error) {
    return { ok: false, error_msg: `Lost access to the page (${error.message}). Click the pass4browser button again.` }
  }
  try {
    const [{ result }] = await chrome.scripting.executeScript({
      target,
      func: (origin, values) => globalThis.pass4browser.fill(origin, values),
      args: [origin, values],
    })
    return result
  } catch (error) {
    return { ok: false, error_msg: error.message }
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
