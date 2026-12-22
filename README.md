# <img src="icon.svg" width="40" align="top"> pass4browser

A browser extension for [pass](https://www.passwordstore.org/) UNIX password manager.

- Supported browsers: Chrome, Chrome Canary, Chromium, Edge, Firefox
- Supported OS: Linux, macOS

> [!WARNING]
>
> **Project status:** pass4browser is early and experimental software.
> I (nikitabobko) use pass4browser, but it is still new and relatively unproven.

## Key features

- **Fat native host client, thin extension.** 
  Unlike other pass browser integrations, pass4browser is primarily a desktop application.
  The browser extension neither draws any UI, nor it traverses the `.password-store/`.
  Its only responsibility is to report detected fields to the desktop
  application, and autofill the data provided by the desktop application.

  The extension is a thin client, and the native host application does the heavy lifting.

  This architecture has a few advantages:
  - **Improved security.**
    Only what's needed is transfered to the browser side.
    The extension doesn't get access to your `.password-store/` structure.
  - **Improved user interaction.**
    Browsers limit to what is possible in terms of UI.
    And different browsers impose different limitations...

    pass4browser is an 'always on top' window that automatically collapses and expands as you fill fields on multipage
    sign-in forms. (login and password are on different pages)

- **Gradual autofill.** Login, password and OTP are all filled one-by-one, each after an explicit `Enter` confirmation.

  Gradual autofill has a few side-effects that come for free:
  - First-class support for multipage sign-in forms.
  - First-class support for OTP autofill as it's usually on a separate page.

- [pass-otp](https://github.com/pass-extension/pass-otp) support

- Dotfiles friendly. The config is stored in ~/.config/pass4browser/pass4browser.json

## Installation

Please, don't install it just yet

1. Make sure that your gpg asks you a password in GUI
   (configure pinentry, such as `pinentry-mac`, `pinentry-gnome3`, etc.)
2. Install the extension (TODO: I am in process of publishing it to Chrome and Firefox stores)
   - Firefox: https://addons.mozilla.org/en-US/firefox/addon/pass4browser/
   - Chrome: https://chromewebstore.google.com/detail/pass4browser/pfjdoaclblciiiahickikdpfpgonmhid?authuser=0&hl=en-GB
3. Install the native host. TODO: packaging for different package managers is WIP

## Screenshots

YouTube demo: https://www.youtube.com/watch?v=-8R0R5Y5sVM

<details>

1. pass4browser suggests login candidates from different locations
   ![](./screenshots/1.png)
2. Autofill the password
   ![](./screenshots/2.png)
3. The window collapses after the multipage sign-in form is filled to avoid obstructing the browser window
   ![](./screenshots/3.png)
4. The window expands back on the OTP page
   ![](./screenshots/4.png)

</details>


## Password store organization limitations

All pass integrations have to make some assumptions to how `*.gpg` files are organized in `.password-store`.
pass4browser is no exception.
pass4browser makes only two assumptions:

1. The first line of the file is your password.
2. One account per file.

   Layouts like this are **not** supported
   (different pieces of one logical account are scattered across different files):
   ```
   google.com/password.gpg
   google.com/login.gpg
   ```

Which means that all the following layouts are supported (you can even mix all of them in one `.password-store`):
```
work/google.com/myemail@gmail.com.gpg
google.com/work/myemail@gmail.com/password.gpg
google.com/personal.gpg
```

pass4browser detects logins from the following locations and allows choosing between them during the autofill workflow:
- File name
- Parent directory name
- Explicit `login:`, `email:`, `user:` fields in the file (field names are configurable)
- The second line of the file.
  Or to be precise, the value in the key-value pair in the second line of the file (my personal favorite)

## AI

This project was written primarily by AI.
I assisted AI, guided it and defined the architecture.
If you don't like it, don't use pass4browser.

Nevertheless, I read the code.
I understand the code.
I express my confidence in the code, but I urge you to read it yourself, I am not liable for any damage.
The software is [MIT](./LICENSE.txt) licensed after all.

Here are a couple pointers to make the audit easier:
- [./src/protocol.rs](./src/protocol.rs) -
  The file describes the JSON protocol between the extension and the native host.
  The protocol is minimal and self-explanatory.
- [./src/secret.rs](./src/secret.rs) -
  The file defines a `Secret` monad.
  Anything that is decrypted from gpg and derived from it lives inside the monad.
  The monad makes it trivial to audit the flow of sensitive data.

## Security

Please report vulnerabilities to my email.
You can find my email on https://www.nbobko.com/ (NB: I periodically rotate the public email)

## Contributing

Please report bugs and feature requests to [GitHub Issues](https://github.com/nikitabobko/pass4browser/issues).

Please send patches to [GitHub PRs](https://github.com/nikitabobko/pass4browser/pulls).

## Related projects

The following are more established and well-known browser extensions for pass:

- [browserpass](https://github.com/browserpass/browserpass-extension)
- [gopass](https://github.com/gopasspw/gopassbridge)
