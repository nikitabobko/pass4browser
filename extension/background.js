const HOST_NAME = 'pass4browser'
const PROTOCOL_VERSION = 1

let popupPort
let decryptedWhilePopupClosed

chrome.runtime.onConnect.addListener(port => {
  popupPort = port
  port.onDisconnect.addListener(() => {
    if (popupPort === port) popupPort = undefined
  })
})

chrome.tabs.onRemoved.addListener(tabId => chrome.storage.session.remove(`screen-${tabId}`))

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  handle(message).then(sendResponse, error => sendResponse({ ok: false, error_msg: error.message }))
  return true
})

async function askHost(request) {
  try {
    return await chrome.runtime.sendNativeMessage(HOST_NAME, { v: PROTOCOL_VERSION, ...request })
  } catch (error) {
    throw new Error(`${error.message} Is the native host installed? Run \`pass4browser install\`.`)
  }
}

async function handle({ tabId, host, fill, takeDecrypted }) {
  if (takeDecrypted) {
    if (decryptedWhilePopupClosed?.tabId !== tabId) return { ok: true }
    const decrypted = decryptedWhilePopupClosed
    decryptedWhilePopupClosed = undefined
    return { ok: true, decrypted }
  }
  if (host) {
    const response = await askHost(host)
    // pinentry takes the focus away from the browser, which closes the popup while the host is still decrypting
    if (host._cmd === 'get' && response.ok && !response.needs_pinentry && !popupPort) {
      decryptedWhilePopupClosed = { tabId, entry: host.entry, response }
      // If the browser refuses, the next manually opened popup picks the entry up
      chrome.action.openPopup().catch(() => {})
    }
    return response
  }
  const [{ result: filled }] = await chrome.scripting.executeScript({
    target: { tabId },
    func: fillPage,
    args: [fill],
  })
  return filled ? { ok: true } : { ok: false, error_msg: 'No login fields found on this page' }
}

// Runs inside the page, so it can't reference anything outside its own body
function fillPage({ login, password, otp }) {
  const isTiny = element => {
    const { width, height } = element.getBoundingClientRect()
    return width < 2 || height < 2
  }
  // Sign-in pages may contain invisible decoy fields: booking.com puts an aria-hidden password field,
  // clipped away by a zero-size wrapper, before the visible email field
  const isVisible = input => {
    if (!input.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false
    if (input.closest('[aria-hidden="true"]') || isTiny(input)) return false
    const { right, bottom } = input.getBoundingClientRect()
    if (right + scrollX <= 0 || bottom + scrollY <= 0) return false
    // `overflow` of <body> applies to the viewport, so <body> itself never clips
    for (let ancestor = input.parentElement; ancestor && ancestor !== document.body; ancestor = ancestor.parentElement) {
      if (isTiny(ancestor) && getComputedStyle(ancestor).overflow !== 'visible') return false
    }
    return true
  }
  const inputs = [...document.querySelectorAll('input')]
    .filter(input => isVisible(input) && !input.disabled && !input.readOnly)
  const hint = input => [input.autocomplete, input.name, input.id, input.type].join(' ')

  const passwordInput = inputs.find(input => input.type === 'password')
  const otpInput = inputs.find(input =>
    input.type !== 'password' && /one-time-code|otp|2fa|mfa|one.?time|verification|auth.?code/i.test(hint(input)))
  const textInputs = inputs.filter(input => ['text', 'email', 'tel'].includes(input.type) && input !== otpInput)
  const loginInput = passwordInput
    ? textInputs.findLast(input => input.compareDocumentPosition(passwordInput) & Node.DOCUMENT_POSITION_FOLLOWING)
    : textInputs.find(input => /user|login|email/i.test(hint(input)))

  let filled = 0
  for (const [input, value] of [[loginInput, login], [passwordInput, password], [otpInput, otp]]) {
    if (!input || !value) continue
    input.value = value
    input.dispatchEvent(new Event('input', { bubbles: true }))
    input.dispatchEvent(new Event('change', { bubbles: true }))
    filled++
  }
  return filled
}
