# <img src="icon.svg" width="40" align="top"> pass4browser

A browser extension for [pass](https://www.passwordstore.org/) password manager.

## Key features

- **Fat native host client, thin extension.** 
  Unlike other pass browser integrations, pass4browser is primarily a desktop application.
  The browser extension neither draws any UI, nor it traverses the `.password-store/`.
  Its only responsibility is to report detected fields to the desktop
  application, and autofill the data provided by the desktop application.

  The extension is a thin client, and the native host application does the heavy lifting.

  This architecture has a few advantages:
  - **Improved security.**
    Only what's needed is transfered over the wire.
    The extension doesn't get access to your `.password-store/` structure.
  - **Improved user interaction.**
    Browsers limit to what is possible in terms of UI.
    And different browsers impose different limitations...

    pass4browser is an 'always on top' window that automatically re-appears as you fill fields on different pages.
    (e.g. login and password are on different pages)

- **Gradual autofill.** Login, password and OTP are all filled one-by-one, each after an explicit `Enter` confirmation.

  Gradual autofill has a few side-effects that come for free:
  - First-class support for sites that ask for login and password on different pages.
  - First-class support for OTP autofill.

## Screenshots

todo

## Installation

1. Make sure that your gpg asks you a password in GUI
   (configure pinentry, such as `pinentry-mac`, `pinentry-gnome3`, etc.)
2. Install the extension (TODO: I am in process of publishing it to Chrome and Firefox stores)
3. Install the native host

## Password store organization limitations

All pass integrations have to make some assumptions to how `*.gpg` files are organized in `.password-store`.
pass4browser makes only two assumptions:

1. The first line of the file is your password.
2. One account per file.

   Layouts like this are **not** supported:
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
If you don't like AI, don't use pass4browser.

Nevertheless, I read the code.
I understand the code.
I express my confidence in the code, but I urge you to read it yourself, I am not liable for any damage.
The software is [MIT](./LICENSE.txt) licensed after all.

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
