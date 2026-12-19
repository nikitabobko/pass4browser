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
    const textInputs = inputs.filter(input => isLoginType(input) && input !== otp)
    const login = password
      ? inputs.slice(0, inputs.indexOf(password)).findLast(input => textInputs.includes(input))
      : textInputs.find(input => /user|login|email|account/i.test(hint(input)))
    return { login, password, otp }
  }

  const findFields = scope => fieldsAmong(fillableInputs(scope))

  const targetFields = (target, kinds) => {
    if (kinds.length === 1) return { [kinds[0]]: target }
    const inputs = inputsIn(target.form ?? document)
      .filter(input => input === target || (isFillable(input) && (isLoginType(input) || isPasswordType(input))))
    const index = inputs.indexOf(target)
    if (isPasswordType(target)) {
      const previous = inputs[index - 1]
      return { login: isLoginType(previous) ? previous : undefined, password: target }
    }
    const next = index < 0 ? undefined : inputs[index + 1]
    return { login: target, password: isPasswordType(next) ? next : undefined }
  }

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

  let anchor
  let stopWatching

  const anchorElement = () => {
    const element = anchor?.deref()
    return element?.isConnected && isVisible(element) ? element : undefined
  }

  const page = () => {
    const element = anchorElement()
    const fields = findFields(element?.form ?? document)
    const kinds = Object.keys(fields).filter(kind => fields[kind])
    return {
      origin: location.origin,
      hostname: location.hostname,
      fields: kinds,
      anchor: kinds.find(kind => kind !== 'password' && fields[kind] === element) ?? null,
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

    detectMenuTarget(targetElementId) {
      let focused = document.activeElement
      while (focused?.shadowRoot?.activeElement) focused = focused.shadowRoot.activeElement
      return detect(globalThis.browser?.menus?.getTargetElement(targetElementId) ?? focused)
    },

    fill(origin, field, value, targetKinds) {
      // Sandboxed frames, data: and file: URLs all have the origin 'null', so it can't tell them apart
      if (origin === 'null') {
        return { outcome: 'failed', error_msg: "Pages without an origin can't be filled" }
      }
      if (location.origin !== origin) {
        return { outcome: 'origin_changed', page_origin: location.origin }
      }
      const target = anchorElement()
      if (targetKinds && !target) {
        return { outcome: 'failed', error_msg: 'The field you right-clicked is no longer on the page' }
      }
      if (targetKinds && !['input', 'textarea'].includes(target.localName)) {
        return { outcome: 'failed', error_msg: 'Only text fields can be filled' }
      }
      const input = targetKinds
        ? targetFields(target, targetKinds)[field]
        : findFields(target?.form ?? document)[field] ?? findFields(document)[field]
      if (!input) return { outcome: 'failed', error_msg: `No ${field === 'otp' ? 'OTP' : field} field found on this page` }
      const inputs = field === 'password' && targetKinds?.length !== 1 ? withSiblingPasswords(input) : [input]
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
      stopWatching = observe(() => {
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
    },
  }
}
