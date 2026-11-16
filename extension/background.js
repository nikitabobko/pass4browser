const HOST_NAME = 'pass4browser'
const PROTOCOL_VERSION = 1

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  handle(message).then(sendResponse, error => sendResponse({ ok: false, error_msg: error.message }))
  return true
})

async function handle({ host, fill }) {
  if (host) {
    try {
      return await chrome.runtime.sendNativeMessage(HOST_NAME, { v: PROTOCOL_VERSION, ...host })
    } catch (error) {
      throw new Error(`${error.message} Is the native host installed? Run \`pass4browser install\`.`)
    }
  }
  const [{ result: filled }] = await chrome.scripting.executeScript({
    target: { tabId: fill.tabId },
    func: fillPage,
    args: [fill],
  })
  return filled ? { ok: true } : { ok: false, error_msg: 'No login fields found on this page' }
}

// Runs inside the page, so it can't reference anything outside its own body
function fillPage({ login, password, otp }) {
  const inputs = [...document.querySelectorAll('input')]
    .filter(input => input.getClientRects().length && !input.disabled && !input.readOnly)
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
