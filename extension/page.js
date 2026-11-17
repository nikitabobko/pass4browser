// Injected on demand and registered as a content script, so it may run more than once in a page
if (!globalThis.pass4browser) {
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
  const hint = input => [input.autocomplete, input.name, input.id, input.type].join(' ')

  const findFields = (scope = document) => {
    const inputs = [...scope.querySelectorAll('input')]
      .filter(input => isVisible(input) && !input.disabled && !input.readOnly)
    const password = inputs.find(input => input.type === 'password')
    const otp = inputs.find(input =>
      input.type !== 'password' && /one-time-code|otp|2fa|mfa|one.?time|verification|auth.?code/i.test(hint(input)))
    const textInputs = inputs.filter(input => ['text', 'email', 'tel'].includes(input.type) && input !== otp)
    const login = password
      ? textInputs.findLast(input => input.compareDocumentPosition(password) & Node.DOCUMENT_POSITION_FOLLOWING)
      : textInputs.find(input => /user|login|email|account/i.test(hint(input)))
    return { login, password, otp }
  }

  let anchor

  const anchorElement = () => {
    const element = anchor?.deref()
    return element?.isConnected ? element : undefined
  }

  const page = () => {
    const element = anchorElement()
    const fields = findFields(element?.form ?? document)
    const kinds = Object.keys(fields).filter(kind => fields[kind])
    return {
      origin: location.origin,
      fields: kinds,
      anchor: kinds.find(kind => fields[kind] === element) ?? null,
    }
  }

  const detect = element => {
    anchor = element ? new WeakRef(element) : undefined
    return page()
  }

  globalThis.pass4browser = {
    findFields,
    page,
    detect,

    detectMenuTarget(targetElementId) {
      return detect(globalThis.browser?.menus?.getTargetElement(targetElementId) ?? document.activeElement)
    },

    fill(origin, values) {
      if (location.origin !== origin) {
        return { ok: false, error_msg: `The page is now ${location.origin}, not ${origin}` }
      }
      const fields = findFields(anchorElement()?.form ?? document)
      const filled = []
      for (const kind of Object.keys(fields)) {
        const input = fields[kind]
        if (!input || !values[kind]) continue
        input.value = values[kind]
        input.dispatchEvent(new Event('input', { bubbles: true }))
        input.dispatchEvent(new Event('change', { bubbles: true }))
        filled.push(kind)
      }
      return { ok: true, filled }
    },
  }
}
