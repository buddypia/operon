# Screen: the PATH read failure notice

Nothing is re-arranged. The only new thing a person reads is one sentence in the
existing notice banner, shown at startup when the login shell's `PATH` could not
be read. Width is the main window's banner at 1280px.

Normal start: unchanged — no message.

After a failed read (persistent, stays until closed):

```
┌──────────────────────────────────────────────────────────────── 1280px ─┐
│ シェルの PATH を読み取れませんでした（コマンドが 5s でタイムアウトしま │
│ した）。標準の場所（Homebrew など）だけで CLI を探します。          ✕ │
└──────────────────────────────────────────────────────────────────────────┘
```

Too long: a long reason wraps inside the banner as every notice does. Shown with
a migration notice: both sentences in one banner, the migration notice first, as
`new_with_instance_locks` already joins them.
