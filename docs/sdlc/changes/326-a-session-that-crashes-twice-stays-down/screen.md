# Screen: the give-up notice

Nothing is re-arranged. The only new thing a person reads is one sentence in the
existing notice banner, shown when a session has crashed again after its fifth
automatic retry. Width is the main window's banner at 1280px.

Before (crash inside 15 s): no message; the session sits stopped in 要対応.

After, while a retry waits: unchanged — no message, the session sits stopped in
要対応, then comes back with the existing toast:

```
┌──────────────────────────────────────────────────────────────── 1280px ─┐
│ 強制終了されたセッションを自動で復元しました: セッション3            ✕ │
└──────────────────────────────────────────────────────────────────────────┘
```

After the fifth retry fails (persistent, stays until closed):

```
┌──────────────────────────────────────────────────────────────── 1280px ─┐
│ セッション3 は自動復元のあとも繰り返し終了したため、自動での復元を止め │
│ ました。「再試行」か「再開」を押すと再開できます。                  ✕ │
└──────────────────────────────────────────────────────────────────────────┘
```

Too long: a long session name wraps inside the banner as every notice does.
