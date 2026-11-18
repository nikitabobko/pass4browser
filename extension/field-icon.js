if (!globalThis.pass4browserFieldIcon) {
  globalThis.pass4browserFieldIcon = true

  const ICON_SIZE = 18
  const RESCAN_DELAY_MS = 200
  const OBSERVER_OPTIONS = { childList: true, subtree: true, attributes: true }

  const container = document.createElement('pass4browser-field-icon')
  const shadow = container.attachShadow({ mode: 'closed' })
  // Pages with a strict Content-Security-Policy block <style> elements, but not styles set through CSSOM
  shadow.innerHTML = `
    <svg>
      <symbol id="icon" viewBox="0 0 128 128">
        <defs>
          <g id="bars" fill="none"><path d="M68 60 V13 L26 83 H68" stroke-linejoin="round"/></g>
          <g id="shapes">
            <path d="M68 13 L26 83 H68 Z" stroke="none"/>
            <rect x="59" y="24" width="18" height="100"/>
            <path d="M68 4 H81 A30 30 0 0 1 81 64 H68 Z" stroke-linejoin="round"/>
            <rect x="73" y="70" width="21" height="14"/>
            <rect x="73" y="90" width="17" height="14"/>
            <rect x="73" y="110" width="13" height="14"/>
          </g>
        </defs>
        <g fill="#1f2937" stroke="#1f2937">
          <use href="#bars" stroke-width="26"/>
          <use href="#shapes" stroke-width="8"/>
          <rect x="77" y="84" width="17" height="6" stroke="none"/>
          <rect x="77" y="104" width="13" height="6" stroke="none"/>
        </g>
        <g fill="#fbbf24" stroke="#fbbf24">
          <use href="#bars" stroke-width="18"/>
          <use href="#shapes" stroke="none"/>
        </g>
        <circle cx="81" cy="25" r="8" fill="#1f2937"/>
        <path d="M59 46 V74 H42 Z" fill="#1f2937"/>
      </symbol>
    </svg>`
  Object.assign(shadow.querySelector('svg').style, { position: 'absolute', width: '0', height: '0', overflow: 'hidden' })
  document.documentElement.append(container)

  const icons = new Map()
  let reportedPage

  const createIcon = input => {
    const button = document.createElement('button')
    button.title = 'Fill from pass4browser'
    button.style.setProperty('all', 'initial')
    Object.assign(button.style, { position: 'fixed', zIndex: '2147483647', cursor: 'pointer' })
    button.innerHTML = '<svg><use href="#icon"/></svg>'
    Object.assign(button.firstChild.style, { display: 'block', width: '100%', height: '100%' })
    // Keeps the focus in the input
    button.onmousedown = event => event.preventDefault()
    button.onclick = event => {
      event.preventDefault()
      event.stopPropagation()
      chrome.runtime.sendMessage({ trigger: 'field_icon', page: globalThis.pass4browser.detect(input) })
    }
    shadow.append(button)
    return button
  }

  const isTransparent = color => color === 'transparent' || /^rgba\(.*,\s*0\)$|\/\s*0\)$/.test(color)

  const hasVisibleShadow = boxShadow => boxShadow !== 'none' && boxShadow.match(/(?:[^,(]|\([^)]*\))+/g).some(layer => {
    const lengths = layer.match(/-?[\d.]+px/g) ?? []
    const color = layer.replace(/-?[\d.]+px|inset/g, '').trim()
    return !isTransparent(color) && lengths.some(length => parseFloat(length) !== 0)
  })

  const hasFrame = element => {
    const style = getComputedStyle(element)
    return ['Top', 'Right', 'Bottom', 'Left'].some(side =>
      parseFloat(style[`border${side}Width`]) > 0
      && !['none', 'hidden'].includes(style[`border${side}Style`])
      && !isTransparent(style[`border${side}Color`]))
      || hasVisibleShadow(style.boxShadow)
      || !isTransparent(style.backgroundColor)
  }

  const frameOf = input => {
    if (hasFrame(input)) return input
    const height = input.getBoundingClientRect().height
    for (let element = input.parentElement, depth = 0; element && depth < 4; element = element.parentElement, depth++) {
      if (element.getBoundingClientRect().height >= height * 2) break
      if (hasFrame(element)) return element
    }
    return input
  }

  const reposition = () => {
    for (const [input, button] of icons) {
      const rect = frameOf(input).getBoundingClientRect()
      const size = Math.min(ICON_SIZE, rect.height)
      Object.assign(button.style, {
        width: `${size}px`,
        height: `${size}px`,
        left: `${rect.right + 4}px`,
        top: `${rect.top + (rect.height - size) / 2}px`,
      })
    }
  }

  const rescan = () => {
    const { fillableInputs, fieldsAmong, isPasswordType } = globalThis.pass4browser
    const candidates = fillableInputs(document, root => observer.observe(root, OBSERVER_OPTIONS))
    const inputs = new Set([...Object.values(fieldsAmong(candidates)).filter(Boolean), ...candidates.filter(isPasswordType)])
    for (const [input, button] of icons) {
      if (inputs.has(input)) continue
      button.remove()
      icons.delete(input)
    }
    for (const input of inputs) {
      if (!icons.has(input)) icons.set(input, createIcon(input))
    }
    reposition()

    const page = JSON.stringify(globalThis.pass4browser.page())
    if (page === reportedPage) return
    reportedPage = page
    chrome.runtime.sendMessage({ pageChanged: JSON.parse(page) }).catch(() => {})
  }

  let rescanTimer
  const scheduleRescan = () => {
    if (!rescanTimer) {
      rescanTimer = setTimeout(() => {
        rescanTimer = undefined
        rescan()
      }, RESCAN_DELAY_MS)
    }
  }

  let repositionFrame
  const scheduleReposition = () => {
    if (!repositionFrame) {
      repositionFrame = requestAnimationFrame(() => {
        repositionFrame = undefined
        reposition()
      })
    }
  }

  // Mutations inside shadow roots aren't reported to observers of the document
  const observer = new MutationObserver(scheduleRescan)
  observer.observe(document.documentElement, OBSERVER_OPTIONS)
  addEventListener('scroll', scheduleReposition, { capture: true, passive: true })
  addEventListener('resize', scheduleReposition, { passive: true })
  rescan()
}
