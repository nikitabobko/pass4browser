// Injected on demand and registered as a content script, so it may run more than once in a page
if (!globalThis.pass4browser) {
  const parentOf = element => element.parentElement ?? element.getRootNode().host
  const isTiny = element => {
    const { width, height } = element.getBoundingClientRect()
    return width < 2 || height < 2
  }
  // Sign-in pages may contain invisible decoy fields: booking.com puts an aria-hidden password field,
  // clipped away by a zero-size wrapper, before the visible email field
  const isVisible = input => {
    if (!input.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false
    if (isTiny(input)) return false
    for (let element = input; element; element = parentOf(element)) {
      if (element.getAttribute('aria-hidden') === 'true') return false
    }
    const { right, bottom } = input.getBoundingClientRect()
    if (right + scrollX <= 0 || bottom + scrollY <= 0) return false
    // `overflow` of <body> applies to the viewport, so <body> itself never clips
    for (let ancestor = parentOf(input); ancestor && ancestor !== document.body; ancestor = parentOf(ancestor)) {
      if (isTiny(ancestor) && getComputedStyle(ancestor).overflow !== 'visible') return false
    }
    return true
  }
  const hint = input => [input.autocomplete, input.name, input.id, input.type].join(' ')

  // reddit.com renders its login fields inside the open shadow roots of <faceplate-text-input>
  const inputsIn = (scope, onShadowRoot) => [...scope.querySelectorAll('*')].flatMap(element => {
    if (element.localName === 'input') return [element]
    if (!element.shadowRoot) return []
    onShadowRoot?.(element.shadowRoot)
    return inputsIn(element.shadowRoot, onShadowRoot)
  })

  const isFillable = input => isVisible(input) && !input.disabled && !input.readOnly
  const isLoginType = input => ['text', 'email', 'tel'].includes(input?.type)
  const isPasswordType = input => input?.type === 'password'

  const fillableInputs = scope => inputsIn(scope).filter(isFillable)

  const fieldsAmong = inputs => {
    const password = inputs.find(isPasswordType)
    const otp = inputs.find(input =>
      !isPasswordType(input) && /one-time-code|otp|2fa|mfa|one.?time|verification|auth.?code/i.test(hint(input)))
    const isLoginCandidate = input => isLoginType(input) && input !== otp
    const login = password
      ? inputs.slice(0, inputs.indexOf(password)).findLast(isLoginCandidate)
      : inputs.find(input => isLoginCandidate(input) && /user|login|email|account/i.test(hint(input)))
    return { login, password, otp }
  }

  const findFields = scope => fieldsAmong(fillableInputs(scope))

  const passwordPurpose = input => input.autocomplete.split(' ').find(token => token.endsWith('-password'))

  const isSiblingPassword = (password, input) => {
    const purposes = [passwordPurpose(password), passwordPurpose(input)]
    if (!password.form) return !input.form && purposes.every(purpose => purpose === 'new-password')
    return purposes.includes(undefined) || purposes[0] === purposes[1]
  }

  const withSiblingPasswords = password => [password, ...fillableInputs(password.form ?? document)
    .filter(input => input !== password && isPasswordType(input) && isSiblingPassword(password, input))]

  // account.apple.com ignores input into a field that isn't focused. Browsers don't fire focus events
  // while their window is in the background, e.g. behind the pass4browser window
  const focus = input => {
    input.focus()
    if (document.hasFocus()) return
    input.dispatchEvent(new FocusEvent('focus'))
    input.dispatchEvent(new FocusEvent('focusin', { bubbles: true, composed: true }))
  }

  // Mutations inside shadow roots aren't reported to observers of the document
  const observe = onChange => {
    const options = { childList: true, subtree: true, attributes: true }
    const observeShadowRoots = () => inputsIn(document, root => observer.observe(root, options))
    let timer
    const observer = new MutationObserver(() => {
      timer ??= setTimeout(() => {
        timer = undefined
        observeShadowRoots()
        onChange()
      }, 200)
    })
    observer.observe(document.documentElement, options)
    observeShadowRoots()
    return () => {
      clearTimeout(timer)
      observer.disconnect()
    }
  }

  const GLOW_WIDTH = 2
  const GLOW_SPOT = 'conic-gradient(rgb(245 158 11 / 0.95), rgb(245 158 11 / 0) 0.18turn 0.82turn, rgb(245 158 11 / 0.95))'
  const GLOW_LAYERS = [
    { thickness: 10, blur: 10, background: `${GLOW_SPOT}, rgb(251 191 36 / 0.45)`, spins: true },
    { thickness: GLOW_WIDTH, blur: 1, background: 'rgb(251 191 36 / 0.7)', spins: false },
  ]
  const glows = new Map()
  const glowLayer = document.createElement('pass4browser-glow')
  const glowRoot = glowLayer.attachShadow({ mode: 'closed' })
  let glowFrame

  const fieldInputs = () => {
    const { login, password, otp } = findFields(anchorElement()?.form ?? document)
    return [login, ...(password ? withSiblingPasswords(password) : []), otp].filter(Boolean)
  }

  // Styles go through CSSOM, because pages with a strict Content-Security-Policy block <style> elements
  const createGlow = () => {
    const glow = document.createElement('div')
    Object.assign(glow.style, { position: 'fixed', zIndex: '2147483647', pointerEvents: 'none' })
    for (const { thickness, blur, background, spins } of GLOW_LAYERS) {
      const layer = glow.appendChild(document.createElement('div'))
      Object.assign(layer.style, { position: 'absolute', inset: '0', filter: `blur(${blur}px)` })
      const ring = layer.appendChild(document.createElement('div'))
      Object.assign(ring.style, {
        position: 'absolute',
        inset: `${-thickness / 2}px`,
        padding: `${thickness}px`,
        mask: 'linear-gradient(#000 0 0) content-box exclude, linear-gradient(#000 0 0)',
      })
      const stretcher = ring.appendChild(document.createElement('div'))
      Object.assign(stretcher.style, { position: 'absolute', inset: '0' })
      const spinner = stretcher.appendChild(document.createElement('div'))
      Object.assign(spinner.style, { position: 'absolute', left: '50%', top: '50%', translate: '-50% -50%', background })
      if (spins) spinner.animate([{ rotate: '0turn' }, { rotate: '1turn' }], { duration: 4000, iterations: Infinity })
    }
    glowRoot.append(glow)
    return glow
  }

  const positionGlows = () => {
    for (const [input, glow] of glows) {
      const { left, top, width, height } = input.getBoundingClientRect()
      const cornerRadius = getComputedStyle(input).borderTopLeftRadius
      const radius = Math.min(parseFloat(cornerRadius) * (cornerRadius.endsWith('%') ? Math.min(width, height) / 100 : 1), Math.min(width, height) / 2)
      Object.assign(glow.style, {
        left: `${left - GLOW_WIDTH / 2}px`,
        top: `${top - GLOW_WIDTH / 2}px`,
        width: `${width + GLOW_WIDTH}px`,
        height: `${height + GLOW_WIDTH}px`,
        display: width && height ? 'block' : 'none',
      })
      const stretch = Math.max(width / height, 1) ** 0.7
      GLOW_LAYERS.forEach(({ thickness }, index) => {
        const ring = glow.children[index].firstChild
        const stretcher = ring.firstChild
        const diagonal = `${Math.ceil(Math.hypot(width + GLOW_WIDTH + thickness, height + GLOW_WIDTH + thickness))}px`
        ring.style.borderRadius = `${radius + (GLOW_WIDTH + thickness) / 2}px`
        stretcher.style.scale = `${stretch} 1`
        Object.assign(stretcher.firstChild.style, { width: diagonal, height: diagonal })
      })
    }
    glowFrame = requestAnimationFrame(positionGlows)
  }

  const highlight = inputs => {
    for (const [input, glow] of glows) {
      if (inputs.includes(input)) continue
      glow.remove()
      glows.delete(input)
    }
    for (const input of inputs) {
      if (!glows.has(input)) glows.set(input, createGlow())
    }
    if (glows.size && !glowFrame) {
      document.documentElement.append(glowLayer)
      positionGlows()
    } else if (!glows.size && glowFrame) {
      cancelAnimationFrame(glowFrame)
      glowFrame = undefined
      glowLayer.remove()
    }
  }

  let anchor
  let stopWatching

  const anchorElement = () => {
    const element = anchor?.deref()
    return element?.isConnected && isVisible(element) ? element : undefined
  }

  const page = () => {
    const fields = findFields(anchorElement()?.form ?? document)
    return {
      origin: location.origin,
      hostname: location.hostname,
      fields: Object.keys(fields).filter(kind => fields[kind]),
    }
  }

  const detect = element => {
    anchor = element ? new WeakRef(element) : undefined
    return page()
  }

  globalThis.pass4browser = {
    fillableInputs,
    fieldsAmong,
    isPasswordType,
    observe,
    detect,

    fill(origin, field, value) {
      // Sandboxed frames, data: and file: URLs all have the origin 'null', so it can't tell them apart
      if (origin === 'null') {
        return { outcome: 'failed', error_msg: "Pages without an origin can't be filled" }
      }
      if (location.origin !== origin) {
        return { outcome: 'origin_changed', page_origin: location.origin }
      }
      const target = anchorElement()
      const input = findFields(target?.form ?? document)[field] ?? findFields(document)[field]
      if (!input) return { outcome: 'failed', error_msg: `No ${field === 'otp' ? 'OTP' : field} field found on this page` }
      const inputs = field === 'password' ? withSiblingPasswords(input) : [input]
      for (const input of inputs) {
        focus(input)
        input.value = value
        input.dispatchEvent(new Event('input', { bubbles: true, composed: true }))
        input.dispatchEvent(new Event('change', { bubbles: true }))
      }
      return { outcome: 'filled' }
    },

    watch() {
      if (stopWatching) return
      let reportedPage = JSON.stringify(page())
      highlight(fieldInputs())
      stopWatching = observe(() => {
        highlight(fieldInputs())
        const current = page()
        const json = JSON.stringify(current)
        if (json === reportedPage) return
        reportedPage = json
        chrome.runtime.sendMessage({ pageChanged: current }).catch(() => {})
      })
    },

    unwatch() {
      stopWatching?.()
      stopWatching = undefined
      highlight([])
    },
  }
}
