const ALL_SITES = { origins: ['http://*/*', 'https://*/*'] }
const params = new URLSearchParams(location.search)

chrome.action.setPopup({ tabId: Number(params.get('tab')), popup: '' })

const message = document.getElementById('message')
params.get('message').split('`').forEach((part, index) => {
  message.append(index % 2 ? Object.assign(document.createElement('code'), { textContent: part }) : part)
})

const allow = document.getElementById('allow')
chrome.permissions.contains(ALL_SITES).then(granted => { allow.hidden = granted })
allow.onclick = () => chrome.permissions.request(ALL_SITES).then(granted => { if (granted) close() })
