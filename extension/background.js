const HOST_NAME = 'pass4browser'
const PROTOCOL_VERSION = 2
const ALL_URLS = { origins: ['<all_urls>'] }
const FIELD_ICON_SCRIPT = 'field-icon'
const FIELD_ICON_MENU = 'field-icon'
const FILL_MENU = 'fill'
const FILL_SUBMENUS = [
  // Firefox treats `&` as an access key marker
  { id: 'fill-all', title: `Fill login ${globalThis.browser ? '&&' : '&'} password`, kinds: ['login', 'password'] },
  { id: 'fill-login', title: 'Fill login only', kinds: ['login'] },
  { id: 'fill-password', title: 'Fill password only', kinds: ['password'] },
  { id: 'fill-otp', title: 'Fill OTP only', kinds: ['otp'] },
]
const INSTALL_HINT = 'Is the native host installed? Run `pass4browser install`.'
const FRAME_PRIORITY = ['password', 'otp', 'login']
const SPINNER_FRAMES = 12
const SPINNER_FRAME_MS = 80

const sessions = new Map()
let spinnerFrames

chrome.runtime.onInstalled.addListener(setUp)
chrome.runtime.onStartup.addListener(setUp)
chrome.permissions.onAdded.addListener(syncFieldIcon)
chrome.permissions.onRemoved.addListener(syncFieldIcon)

async function setUp() {
  await chrome.contextMenus.removeAll()
  chrome.contextMenus.create({ id: FILL_MENU, title: 'Fill from pass4browser', contexts: ['editable'] })
  for (const { id, title } of FILL_SUBMENUS) {
    chrome.contextMenus.create({ id, parentId: FILL_MENU, title, contexts: ['editable'] })
  }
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
  const fillMenu = FILL_SUBMENUS.find(menu => menu.id === info.menuItemId)
  if (fillMenu) {
    detect(tab.id, info.frameId, info.targetElementId ?? null)
      .then(({ frameId, result }) => startOrFocus(tab.id, frameId, result, fillMenu.kinds))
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
  detect(tabId)
    .then(({ frameId, result }) => {
      if (sessions.get(tabId) !== session) return
      session.frameId = frameId
      session.targetKinds = null
      postPage(session, result, false)
      return watch(tabId, frameId)
    })
    .catch(() => {
      if (sessions.get(tabId) !== session) return
      endSession(tabId, session)
    })
})

chrome.tabs.onRemoved.addListener(tabId => {
  const session = sessions.get(tabId)
  if (session) endSession(tabId, session)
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

function watch(tabId, frameId) {
  return chrome.scripting.executeScript({
    target: { tabId, frameIds: [frameId] },
    func: () => globalThis.pass4browser.watch(),
  })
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

function startOrFocus(tabId, frameId, page, targetKinds = null) {
  const existing = sessions.get(tabId)
  if (existing) {
    existing.frameId = frameId
    existing.targetKinds = targetKinds
    existing.unfilledKinds = targetKinds
    postPage(existing, page, true)
    watch(tabId, frameId).catch(() => {})
    return
  }
  const session = {
    port: chrome.runtime.connectNative(HOST_NAME),
    frameId,
    targetKinds,
    unfilledKinds: targetKinds,
    ready: false,
  }
  sessions.set(tabId, session)
  session.port.onMessage.addListener(message => onHostMessage(tabId, session, message))
  session.port.onDisconnect.addListener(port => {
    endSession(tabId, session)
    if (session.ready) return
    const reason = port.error?.message ?? chrome.runtime.lastError?.message ?? 'The native host exited.'
    showError(tabId, session.error ?? `${reason} ${INSTALL_HINT}`)
  })
  session.port.postMessage({ _msg: 'start', v: PROTOCOL_VERSION, page: forHost(session, page) })
  watch(tabId, frameId).catch(() => {})
  startSpinner(tabId, session)
}

function endSession(tabId, session) {
  session.port.disconnect()
  if (sessions.get(tabId) === session) sessions.delete(tabId)
  clearInterval(session.spinner)
  chrome.action.setIcon({ tabId, path: chrome.runtime.getManifest().action.default_icon }).catch(() => {})
}

async function startSpinner(tabId, session) {
  spinnerFrames ??= drawSpinnerFrames()
  const frames = await spinnerFrames
  if (sessions.get(tabId) !== session) return
  let frame = 0
  session.spinner = setInterval(() => {
    chrome.action.setIcon({ tabId, imageData: frames[frame++ % frames.length] }).catch(() => {})
  }, SPINNER_FRAME_MS)
}

async function drawSpinnerFrames() {
  const icons = await Promise.all(Object.entries(chrome.runtime.getManifest().action.default_icon).map(async ([size, path]) => {
    const response = await fetch(chrome.runtime.getURL(path))
    return [Number(size), await createImageBitmap(await response.blob())]
  }))
  return Array.from({ length: SPINNER_FRAMES }, (_, frame) => {
    const start = 2 * Math.PI * frame / SPINNER_FRAMES
    return Object.fromEntries(icons.map(([size, icon]) => {
      const context = new OffscreenCanvas(size, size).getContext('2d')
      context.drawImage(icon, 0, 0, size, size)
      context.scale(size / 32, size / 32)
      context.beginPath()
      context.arc(23, 23, 9, 0, 2 * Math.PI)
      context.fillStyle = '#1f2937'
      context.fill()
      context.beginPath()
      context.arc(23, 23, 5.5, start, start + 1.5 * Math.PI)
      context.strokeStyle = '#fbbf24'
      context.lineWidth = 3
      context.lineCap = 'round'
      context.stroke()
      return [size, context.getImageData(0, 0, size, size)]
    }))
  })
}

function forHost(session, page) {
  return session.targetKinds ? { ...page, anchor: session.targetKinds[0] } : page
}

function postPage(session, page, focus) {
  session.port.postMessage({ _msg: 'page', page: forHost(session, page), focus })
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
    case 'error':
      session.error = message.error_msg
      return
    case 'fill': {
      const { id, origin, login, password, otp } = message
      const result = await fill(tabId, session.frameId, origin, { login, password, otp }, session.targetKinds)
      if (sessions.get(tabId) !== session) return
      if (result.ok && result.filled.length) {
        session.targetKinds = null
        session.unfilledKinds = session.unfilledKinds?.filter(kind => !result.filled.includes(kind)) ?? null
        if (session.unfilledKinds?.length === 0) {
          endSession(tabId, session)
          return
        }
      }
      session.port.postMessage({ _msg: 'fill_result', id, ...result })
    }
  }
}

async function fill(tabId, frameId, origin, values, targetKinds) {
  const target = { tabId, frameIds: [frameId] }
  try {
    await chrome.scripting.executeScript({ target, files: ['page.js'] })
  } catch (error) {
    return { ok: false, error_msg: `Lost access to the page (${error.message}). Click the pass4browser button again.` }
  }
  try {
    const [{ result }] = await chrome.scripting.executeScript({
      target,
      func: (origin, values, targetKinds) => globalThis.pass4browser.fill(origin, values, targetKinds),
      args: [origin, values, targetKinds],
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
