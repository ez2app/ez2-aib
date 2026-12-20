[English](CHAT-VISUALS.md) | [繁體中文](CHAT-VISUALS.zh-TW.md)

# Chat layout guide

How an AI makes progress, numbers and times clear in a conversation. Direction set by the maintainer on 2026-12-19
after seeing the sketches.
**Status:** step one (labels, ticks, note boxes, headings) is being written; step two (number rows, charts, tabs,
switches, folding, votes) is being designed; the sketch for times and dates is not settled yet.

## 1. Principles
1. **The AI writes only short text; AIB draws the layout.** Every seat's report looks the same. Broken syntax is shown
   as it was written; it may not turn blank or break.
2. **Conclusion first, details after.** The first line is one plain sentence, not the start of a block: notifications
   and message lists show only that line, and the syntax would show. Words a ninth-grader understands, no internal codes. A seat is named with its
   name and its number together.
3. **Nothing important is hidden.** What the person must decide and what went wrong is shown directly, not put in a tab
   or a fold. If it does end up inside one, the heading outside shows that label; the program does this, not the AI's
   memory.
4. **Only real data is drawn.** An estimate looks like an estimate; not measured is written as not measured.
   The numbers are typed by an AI, so "numbers given by this seat" is always printed under the chart; only data AIB
   read itself may go without it.
5. **Nothing new ⇒ one or two sentences.** Nothing is made longer for the sake of the layout.

## 2. Decide what it answers, then how to draw it
| To answer | Use | Not |
|---|---|---|
| Where it stands now | status label + table | an icon instead of words |
| One important number | a large number; with a total, a progress bar too | a single bar |
| Change over time | a line, with the number at its end | many bars |
| Who has more, up to 12 | bars, most to least | a pie chart |
| Long names, or more than 12 | horizontal bars | vertical bars |
| Before and after | two bars, the later one bright | only a percentage |
| Where most of them fall | a distribution in bars, the middle one marked | only the average |
| What was done when | a time bar with a "now" line | a string of times |
| Where a day broke off | a 24-hour bar, stopped parts hatched | words |
| Which days were busiest | a calendar, greener is more | a long table |
| When it is due | a time line, with how long is left beside it | only the date |
| Which step it is at | a step line, up to 6 steps | a long list |
| How people voted | one cell per seat, the conclusion at the right, reasons on click | a tick list |
| The contents are different things | tabs, at most one row and 4 tabs per message | tabs inside tabs |
| The same data seen another way | a small switch (chart / table) | tabs |
| Details | a fold whose heading gives the main point | everything spread out |

## 3. Colour and status
| Status | Colour | When |
|---|---|---|
| In progress | blue | someone is working on it |
| Done | green | that seat says it is finished; whether it was checked is in the receipt |
| Waiting for you | gold | moves only when the person says so |
| Stuck | red | something is wrong and needs handling |

- **A label is not a decision card.** It notifies no one and opens no card. What the person really must decide goes the
  way decisions go.
- The label is what that seat says itself, **not something AIB checked**; it must look different from AIB's own status.
- **There are always words beside the colour.** No status made only of a colour or an icon, and no decorative icons.
- Gold is kept for what matters most: waiting for you, due soon, now, the selected tab.
- The most important line of a chart is the brightest and the others step back. When different things must be told
  apart, each keeps its own colour, also when the order changes.
- Colours always come from the theme's variables, checked in dark and in light; text contrast is at least 4.5:1.

## 4. Charts
- The title says what it is, not what to think of it. Unit, range and a last bucket that is not full yet go under the
  title.
- Numbers stand on the bar or at the end of the line; where numbers are written, no grid lines. One vertical axis per
  chart, starting at 0.
- A legend only for two kinds or more. **Measured is solid, estimated is hatched.**
- Hovering, tapping or selecting by keyboard shows one full sentence; the same data can be switched to a table.

## 5. Times
- The date and how long is left go together: "12/25 20:00, 6 days left". Under a day, give hours and minutes.
- A span gives start, end and length: "18:47 to 19:00, 13 min". Times are filled in by the program (not built yet);
  until then, look up the time before writing it.
- Only the one due soonest is gold. Empty means nothing was being done.

## 6. Ticks and note boxes
- Ticks: a white tick on a green disc, an empty circle for not done, about 20px, level with the text; finished text is
  not struck through. They only show; they may not look as if they can be pressed.
- At most one note box per message. AIB prints its title, "message content · important". There are three kinds only:
  `IMPORTANT`, `WARNING`, `NOTE`; any other is shown as a plain quote. The AI cannot choose a title, so that it cannot
  write "AIB needs your approval".
- **Over the limit** (1 note box, 4 tabs, 6 steps): the rest is shown as it was written; nothing is dropped silently.

## 7. Security
- All text is escaped first, and only a fixed few tags are produced. Charts take only numbers and short words, no HTML,
  and load nothing from outside; the number of rows and the length are limited.
- What an AI writes **has no on/off switches, buttons or input boxes**, and may not look like an approval card, a
  fingerprint window or a system message. Real switches are only on the settings page and on AIB's own cards.
- **Characters that cannot be seen, and those that change the writing direction, are shown as visible marks.** Otherwise
  words can be hidden or turned around.
- A link shows where it really goes; only http and https are allowed; pictures do not load by themselves.
- Tabs, switches and folds only change what is shown. They send nothing, store nothing and call no AI.
- No keys, host names, IP addresses or customer domains (R28).

## 8. Power and ease of use
- An animation plays once, the first time it appears. It does not play while the tab is hidden, does not play again on
  a redraw, and does not move when the system asks for reduced motion. No timers (R13, R15).
- Tabs and switches work with the left and right arrow keys, and the selected one can be seen. At phone width, number
  rows become two columns, the step line stands upright, and only the table itself scrolls sideways.
- The words of all four languages fit (R22). Opened and looked at on both macOS and Windows, Linux compatible (R16);
  not tied to one browser.

## 9. Acceptance
- [ ] One screenshot each in dark, light and phone width, looked at by the author
- [ ] Broken syntax, over-long text and injected HTML are all shown as written
- [ ] Redrawing old messages does not replay animations; with motion off the numbers are still there
- [ ] Everything can be reached with the keyboard alone
- [ ] Text contrast measured, at least 4.5:1
- [ ] All four languages fit
- [ ] Opened on both macOS and Windows
- [ ] What the person must decide and what went wrong is not inside a tab or a fold
- [ ] No timer runs while the tab is hidden
- [ ] Both reviews passed before it goes into the built-in preview for the person to click

Sketches (internal files): chat-design-r1, r3, bars1, time1.
