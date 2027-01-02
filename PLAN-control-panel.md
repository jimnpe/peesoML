# PLAN: the control panel

Status: planned, not built. The code name is **panel** (switch `PEESO_PANEL=on|off`, off by default).

A web page to control peeso that builds itself. Each part of peeso (a crate or a plugin) declares its own settings, and the panel lists them in tabs. Adding a plugin adds its tab, and removing it removes the tab. Nobody edits the panel for that.

## One declaration, used everywhere

A part declares each setting once. The panel, the command line, the environment variables and the reference page in the docs are all made from that declaration, so they can't disagree.

| Field | Meaning |
| :--- | :--- |
| Id | `historian.recheck`, never reused for something else |
| Name and help | One plain sentence on what it does, and what it costs or sends out |
| Type, default, limits | See below |
| Who may change it | Admin, or each person for themselves |
| Takes effect | At once, or after a restart |
| Depends on | Hidden or greyed out unless another setting is on |
| Care | Normal, or "danger zone": explained and confirmed first |

## The control fits the type

| Type | Control |
| :--- | :--- |
| Yes or no | Switch |
| Number within limits | Slider with a number box |
| One of a few | Buttons or a list |
| Several of a few | Tick boxes |
| Length of time | Number and unit ("15 minutes") |
| Date, time | Date and time pickers |
| Recurring time | Schedule picker: every day, week, month or year, on which days, at what time |
| List (blocked sites, topics) | Rows to add and remove |
| Text | Text box |
| Secret | Write-only box. It shows that one is set, never what it is |
| Action | Button ("Check now", "Pause everything") |
| Status | Read-only: a number, a progress bar, a last error |

A type that the panel doesn't know is shown read-only with its value, never guessed at. New types are added to the panel, not by a plugin.

## More than settings

A part can also declare a **table** the panel can show, with the actions allowed on a row. That covers the historian without special code:

- the queue of gaps, with add, drop and move up;
- a fact's history: beginning, end, what replaced it, sources;
- trust scores, with an override;
- the log of what was looked up and sent out.

## Rules

- **peeso decides, not the page.** Every change is checked by peeso against the declaration, whatever the page sent.
- **A plugin gives data, never code.** No HTML, scripts or styles from a plugin. Its texts are shown as plain text.
- **Declared settings only.** A plugin can't show or change another part's settings.
- **Some things are no settings** and never appear as one: the crisis replies, the rules for living people and anyone under 18, obeying robots.txt, credits, the accuracy gates and the privacy rules.
- **An environment variable wins.** A setting fixed in the compose file is shown locked, with the reason.
- **Everything is logged:** who changed what, from what, to what, and when. Each change can be undone, and a tab can go back to its defaults. Secrets are logged as "changed" only.
- **People's privacy:** an admin sees the settings of the shared parts. Each person sees and changes their own. No one sees another person's.

## How it runs

- Served by peeso itself on its own port. No new service, no web framework, nothing loaded from other sites.
- Plain pages that work without scripts. Scripts only make them nicer.
- Usable on a phone, with a keyboard and with a screen reader, light and dark.
- Home network only, and off until an admin turns it on. Signing in is needed from the start, with protection against other sites sending changes in someone's name. Passkeys come with PLAN-users-access-and-mcp.md.
- It is a page beside LibreChat, not inside it.

## Stages

1. **Declarations.** Move today's settings into declarations. Command line, environment variables and docs come from them.
   *Gate:* every setting works as before, and one that isn't declared fails the build.
2. **The panel, settings only.** Tabs, all control types, sign-in, log and undo.
   *Gate:* a made-up test plugin with one setting of every type appears and works without a change to the panel, and leaves nothing behind when removed. Values outside the limits, other people's settings and changes sent from another site are all refused.
3. **Tables and actions,** with the historian as the first user.

## The honest limit

A page that builds itself is tidy, but plain. It puts settings in order; it can't know which ones matter most. So each part marks at most five settings as basic, and the rest sit under "More".
