# End-to-end tests

These tests run the real app with a virtual Stream Deck, and control its window through WebDriver. They cover what has to keep working for existing users: showing and pressing keys, the settings pages of plugins, profiles, and the assistant.

They only run on Linux. In addition to the [requirements for building](https://v2.tauri.app/start/prerequisites/), install `webkit2gtk-driver`, `xvfb`, `dbus` and `tauri-driver` (`cargo install tauri-driver --locked`). Then build the app in the root of the repository, and run the tests in the `tests` folder:

```sh
deno task tauri build --debug --no-bundle
cd tests
deno task e2e
```

To run some of the tests, add a part of their name, as in `deno task e2e --filter "Switch Profile"`. If `E2E_SCREENSHOTS` is set to a folder, a picture of the window is saved there when a test fails.

Each test starts the app with a temporary home folder, so your own configuration is not touched.

- `harness.ts` starts the app and has everything to control it
- `plugin/` is the plugin that provides the virtual device and three actions. It only passes messages between the app and the tests.
