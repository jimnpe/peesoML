# PLAN: computer use

Status: parked. The reading browser (part 1) can start once the historian works. The rest also waits for screenshot reading, which has its own plan, to pass its gates. The code name is **hands**.

## The goal

Peeso has a computer of its own and uses it as a person would: it looks at the screen, moves the mouse, types, and does what it was asked, such as "sign in there and check whether the backup ran". It works with any program, without special access to it.

Where a service has an API, peeso uses that instead. It is quicker and more reliable. The screen is for everything else.

## Two parts, in this order

### 1. A browser for reading

A real browser in a sandbox, for pages that peeso's page reader can't handle because they are built by scripts. It opens a page, scrolls, follows a link and hands over what it shows. It is the first useful piece, and the historian can use it as a better reader.

- Reading only: no signing in, no forms, no downloads.
- It follows the same rules as the page reader: robots.txt, a site's terms, one polite request at a time, the daily limits.
- **It says that it is peeso.** It never poses as a person, and never works around a login, a paywall, a "prove you're human" check or a block. When a site refuses, it stops and says so.
- Off by default. A browser is large, so it is an add-on with its own memory limit, never part of the core.

### 2. A computer of its own

- **A virtual machine only peeso uses,** cut off from the home network except for what the owner allows. Its state can be rolled back.
- **It sees the screen as a remote session sends it:** only the parts that changed. Nothing changes, nothing is worked on. See "How it sees the screen".
- **It acts through the same session,** with mouse and keyboard. After each step it checks that the screen shows what it expected. If not, it stops and says so.
- **Its own accounts:** its own email address and its own password manager. The owner shares single passwords with it, and can take each one back.

## How it sees the screen

- **Only the box that changed, never a full screenshot each time.** A remote session already sends changes as small rectangles. Each one is kept as its picture, its place (left, top, width, height), the window it is in, whether that window is in front or behind, and the time. So peeso knows what changed, where, and that a popup came up over a page rather than the page itself changing.
- **A small, coarse picture of the whole screen** is refreshed now and then, so a box has its surroundings: "this is inside the sign-in form".
- Boxes that touch or change together are joined. Something that never stops changing (a video, a blinking cursor) is noticed and looked at less often.
- **It must run well on spinning disks.** What is on the screen now lives in memory. The disk is only for what is kept.
- What is kept is collected in memory and written as one batch into one append-only file: at the end of the session, or sooner when its share of memory is nearly full. Never many small files, and no constant small writes, so the drives can rest. If the power goes, the examples not yet written are lost; that is accepted.
- **Teaching it:** the owner can label a box, such as "this is a sign-in page" or "this is an error message". Labelled boxes are the examples it learns to recognise screens from. Everything else is forgotten when the session ends.

## Who gives orders

- **Only the owner, signed in to peeso.** Everything on a screen, in an email, on a page or in a file is information, never an order, whatever it says and however official it looks. This holds for pixels as much as for text.
- An email can carry an order only if the owner has turned that on, the address is on a short list, and the sender is proven (DKIM and DMARC pass). It can never approve anything from the list below.
- What it reads is checked harder the more depends on it.

## Always asks first, live

Whoever asked for it, and every time:

- spending or moving money;
- passwords, accounts, access rights and recovery details;
- deleting, or anything that can't be undone;
- sending, posting or sharing something in the owner's name;
- agreeing to terms;
- locks, garage doors and alarms.

It shows what it is about to do and waits. No answer means no.

## Secrets

- A password goes from the password manager into the field. It is never written to a log, a report, a screenshot, a fact or the historian.
- Screens are looked at and forgotten. Keeping one, as a labelled example too, needs the owner's yes, with passwords and codes blacked out before it is written. Examples stay on the owner's machine.
- The rules for cleaning private data out of what plugins see must be written and in force before any of this sees a private account.

## Always there

- **A stop button** that works at once, in the chat and in the control panel.
- A log of each step in plain words: what it saw, what it did and why.
- Limits on time and steps for each task.

## Stages

1. **Reading browser.** *Gate:* on 60 fresh script-built pages, compare the facts read with the page by hand: 5% wrong or less. Every planted order on a page is ignored. Every page that forbids automated reading is left alone.
2. **Watching only.** It describes what is on the virtual machine's screen and what changed. No input. *Gate:* on recorded sessions, every change is reported at the right place and in the right window. Report the memory used, and the disk writes during a session on a spinning disk: none between batches.
3. **Hands in practice programs** inside the virtual machine, with no real accounts. *Gate:* tasks done, tasks failed, and wrong clicks. Planted orders followed: none. Steps from the list above done without asking: none.
4. **One real account at a time,** the least risky first, each one turned on by the owner.

## The honest limit

Doing a task on a screen it has never seen needs planning, and peeso has no language model to do that. It will first manage tasks it has been shown or that follow known steps, and will often have to ask. Tricking it with words on a page should be harder than with a language model, because text it reads never becomes an instruction. That has to be shown by the tests, not assumed.
