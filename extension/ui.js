const MAX_SHOWN_ENTRIES = 100

const $ = id => document.getElementById(id)

let tab
let entries = []
let config
let detected = {}
let entry
let otpTimer
let rawContent = ''
let rawRevealed = false

window.addEventListener('unhandledrejection', event => {
  $('error').textContent = event.reason.message
  event.preventDefault()
})

async function send(message) {
  $('error').textContent = ''
  const response = await chrome.runtime.sendMessage({ ...message, tabId: tab.id })
  if (!response.ok) throw new Error(response.error_msg)
  return response
}

const host = request => send({ host: request })

const screenKey = () => `screen-${tab.id}`

function show(view) {
  for (const id of ['entries-view', 'dialog', 'decrypt-view', 'suggester-view']) $(id).hidden = id !== view
  chrome.storage.session.set({ [screenKey()]: { view, entry } })
}

function showEntries() {
  show('entries-view')
  $('search').focus()
}

function listButton(text, onclick) {
  const button = document.createElement('button')
  button.type = 'button'
  button.textContent = text
  button.onclick = onclick
  return button
}

async function loadEntries() {
  const hostname = tab.url ? new URL(tab.url).hostname : ''
  const response = await host({ _cmd: 'list', hostname })
  entries = response.entries
  $('search').value = response.domain
  $('search').select()
  renderEntries()
}

function renderEntries() {
  const terms = $('search').value.toLowerCase().split(/\s+/).filter(Boolean)
  const shown = entries
    .filter(entry => terms.every(term => entry.toLowerCase().includes(term)))
    .slice(0, MAX_SHOWN_ENTRIES)
  $('entries').replaceChildren(...shown.map(entry => listButton(entry, () => showEntry(entry))))
  $('no-entries').textContent = shown.length ? '' : terms.length ? 'No matching entries' : 'The password store is empty'
}

$('search').oninput = renderEntries

$('entries-view').onkeydown = event => {
  const focusable = [$('search'), ...$('entries').children]
  const index = focusable.indexOf(document.activeElement)
  if (index < 0) return
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    focusable[index + (event.key === 'ArrowDown' ? 1 : -1)]?.focus()
    event.preventDefault()
  } else if (event.key === 'Enter' && index === 0) {
    $('entries').firstChild?.click()
  }
}

$('copy-config-path').onclick = event => copy(event.currentTarget, $('config-path').value)

async function loadConfig() {
  ;({ config, detected } = await host({ _cmd: 'get_config' }))
  renderDetected()
  $('copy-otp-on-autofill').checked = config.automatically_copy_otp_on_autofill ?? true
  renderAutofill()
}

function renderDetected() {
  for (const form of document.querySelectorAll('.detected')) {
    const input = form.elements.path
    input.readOnly = true
    input.value = input.title = detected[form.dataset.key] ?? ''
  }
}

for (const form of document.querySelectorAll('.detected')) {
  const input = form.elements.path
  form.elements.edit.onclick = () => {
    input.readOnly = false
    input.select()
  }
  input.onblur = renderDetected
  form.onsubmit = async event => {
    event.preventDefault()
    if (input.readOnly) return
    const { [form.dataset.key]: _, ...rest } = config
    await host({ _cmd: 'set_config', config: input.value ? { ...rest, [form.dataset.key]: input.value } : rest })
    await loadConfig()
    await loadEntries()
  }
}

async function showEntry(path, { pinentry = true } = {}) {
  entry = path
  const response = await host({ _cmd: 'get', entry: path, no_pinentry: !pinentry })
  if (response.needs_pinentry) {
    $('decrypt-entry').textContent = path
    show('decrypt-view')
    $('decrypt').focus()
    return false
  }
  renderEntry(path, response)
  return true
}

$('decrypt-view').onsubmit = async event => {
  event.preventDefault()
  await showEntry(entry)
}

$('decrypt-cancel').onclick = showEntries

function renderEntry(path, { login, password, alternatives, otp, raw }) {
  entry = path
  rawContent = raw.trimEnd()
  showRaw(false)
  $('login').value = login ?? ''
  $('password').value = password
  $('password').type = 'password'
  $('alternatives').hidden = true
  const logins = login ? [{ login, suggester: 'default' }, ...alternatives] : alternatives
  $('alternatives').replaceChildren(...logins.map(({ login, suggester }) => {
    const button = listButton(` (${suggester})`, () => {
      $('login').value = login
      $('alternatives').hidden = true
    })
    const loginText = document.createElement('span')
    loginText.className = 'login'
    loginText.textContent = login
    button.prepend(loginText)
    return button
  }))
  $('toggle-alternatives').disabled = !logins.length
  showOtp(otp)
  show('dialog')
  $('autofill').focus()
}

function showOtp(otp) {
  clearTimeout(otpTimer)
  $('otp').value = otp?.ok ? otp.code : ''
  $('otp').hidden = $('copy-otp').hidden = !otp?.ok
  $('otp-error').textContent = otp?.error_msg ?? ''
  $('otp-missing').hidden = !!otp
  if (!otp?.ok) return
  // The extra second keeps a clock rounding error from re-requesting the code that is about to expire
  const delay = otp.expires_at * 1000 - Date.now() + 1000
  otpTimer = setTimeout(async () => showOtp((await host({ _cmd: 'get', entry })).otp), delay)
}

function showRaw(revealed) {
  rawRevealed = revealed
  $('raw').value = revealed ? rawContent : '•'.repeat(8)
  $('raw').style.height = ''
  if (revealed) $('raw').style.height = `${$('raw').scrollHeight + $('raw').offsetHeight - $('raw').clientHeight}px`
}

async function copy(button, text) {
  await navigator.clipboard.writeText(text)
  const icon = button.querySelector('use')
  icon.setAttribute('href', '#icon-check')
  setTimeout(() => icon.setAttribute('href', '#icon-copy'), 1000)
}

$('toggle-alternatives').onclick = () => $('alternatives').hidden = !$('alternatives').hidden
$('copy-password').onclick = event => copy(event.currentTarget, $('password').value)
$('copy-otp').onclick = event => copy(event.currentTarget, $('otp').value)
$('reveal-password').onclick = () => $('password').type = $('password').type === 'password' ? 'text' : 'password'
$('reveal-raw').onclick = () => showRaw(!rawRevealed)

$('cancel').onclick = () => {
  clearTimeout(otpTimer)
  $('password').value = ''
  rawContent = ''
  showRaw(false)
  showEntries()
}

document.addEventListener('keydown', event => {
  if (event.key === 'Escape') window.close()
})

document.addEventListener('keydown', event => {
  if (event.key !== 'c' || event.ctrlKey || event.metaKey || event.altKey) return
  if (event.target.matches('input:not([readonly], [type=checkbox]), textarea:not([readonly]), select')) return
  const cancel = [$('cancel'), $('decrypt-cancel'), $('suggester-cancel')].find(button => button.checkVisibility())
  if (!cancel) return
  event.preventDefault()
  cancel.click()
})

document.addEventListener('keydown', event => {
  if (event.key !== 'Enter' || event.target !== document.body) return
  ;[$('dialog'), $('decrypt-view'), $('suggester-view')].find(form => !form.hidden)?.requestSubmit()
})

function copiesOtp() {
  return $('copy-otp-on-autofill').checked && $('otp').value !== ''
}

function renderAutofill() {
  $('autofill').classList.toggle('copy-otp', $('copy-otp-on-autofill').checked)
}

$('copy-otp-on-autofill').onchange = async event => {
  renderAutofill()
  await host({ _cmd: 'set_config', config: { ...config, automatically_copy_otp_on_autofill: event.target.checked } })
  await loadConfig()
}

async function autofill() {
  if (copiesOtp()) await navigator.clipboard.writeText($('otp').value)
  await send({
    fill: {
      login: $('login').value,
      password: $('password').value,
      otp: $('otp').value,
    },
  })
  window.close()
}

$('dialog').onsubmit = async event => {
  event.preventDefault()
  await autofill()
}

function renderSuggesterFields() {
  for (const row of document.querySelectorAll('[data-for]')) {
    row.hidden = !row.dataset.for.split(' ').includes($('suggester-type').value)
  }
}

$('suggester-type').onchange = renderSuggesterFields

function configureSuggester() {
  const { _type, keys = [], format = 'key_value', fallback_login = '' } = config.default_login_suggester
  $('suggester-type').value = _type
  $('suggester-keys').value = keys.join(', ')
  $('suggester-format').value = format
  $('suggester-fallback').value = fallback_login
  renderSuggesterFields()
  show('suggester-view')
}

$('configure-suggester').onclick = configureSuggester

$('suggester-cancel').onclick = () => show('dialog')

$('suggester-view').onsubmit = async event => {
  event.preventDefault()
  // The host drops the fields that the chosen suggester doesn't have
  const default_login_suggester = {
    _type: $('suggester-type').value,
    keys: $('suggester-keys').value.split(',').map(key => key.trim()).filter(Boolean),
    format: $('suggester-format').value,
    fallback_login: $('suggester-fallback').value,
  }
  await host({ _cmd: 'set_config', config: { ...config, default_login_suggester } })
  await loadConfig()
  await showEntry(entry)
}

async function init() {
  chrome.runtime.connect()
  ;[tab] = await chrome.tabs.query({ active: true, currentWindow: true })
  const configLoaded = loadConfig()
  loadEntries()
  const { decrypted } = await send({ takeDecrypted: true })
  if (decrypted) return renderEntry(decrypted.entry, decrypted.response)
  const { [screenKey()]: screen } = await chrome.storage.session.get(screenKey())
  if (!screen || screen.view === 'entries-view') return showEntries()
  let entryShown
  try {
    entryShown = await showEntry(screen.entry, { pinentry: false })
  } catch (error) {
    showEntries()
    throw error
  }
  if (entryShown && screen.view === 'suggester-view') {
    await configLoaded
    configureSuggester()
  }
}

init()
