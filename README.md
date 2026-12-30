# Verso Browser

Verso Browser is an experimental Windows browser workspace built around Servo and a native Rust broker. Project maintainer and contributor: [ArFtw-operative](https://github.com/ArFtw-operative).

The initial milestone uses the pinned upstream Servo 0.9.0 Windows distribution. Servo owns the window, GPU renderer, networking and tab lifetimes. Verso Browser owns the workspace, local library and opt-in assistant. The upstream engine source is [servo/servo at d3c09dc](https://github.com/servo/servo/tree/d3c09dcb1e33f1106af961a2bb2e9db953b1edf8).

## Development status

Under active development. Production readiness, extension interoperability, Windows identity and memory budgets are release gates. See [validation](docs/validation.md) for measured results and open work.

## License

Original project files use MPL-2.0. The Servo distribution includes its own notices at `servo:license`. Upstream code and bundled libraries retain their respective licenses and contributors.

