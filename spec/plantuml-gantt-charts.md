# PlantUML Gantt Charts

PlantUML Gantt charts (PUML-2), lowered to the gantt model (MGANTT-3) and drawn by its scene
builder and ASCII renderer (`sirene_core::plantuml`). Reference:
<https://plantuml.com/gantt-diagram>; the fixtures are written for sirene. Tests: unit tests in
`crates/sirene-core/src/plantuml/gantt.rs`, the fixtures `gantt.puml` and `errors/gantt.puml`
with `crates/sirene-core/tests/plantuml.rs`, and property tests in
`crates/sirene-core/tests/plantuml_props.rs`.

## PGANTT-1 Documents

A `@startgantt` document is a Gantt chart, as is a `@startuml` document whose first deciding
line is `Project starts ...` or `[Task] lasts|requires|starts|ends|happens ...` (PUML-1).
`title` applies; a direction is a warning, and other settings are warnings as in PACT-9.

## PGANTT-2 Tasks

`[Name]` names a task, created at its first mention; `[Name] as [N]` gives it an alias. `\n` in a
name, or in a section's, breaks its line. A task line is clauses joined by `and`:

- `lasts N days`, `requires N weeks` (a week is 7 days), or both (`lasts 1 week and 2 days`);
- `starts WHEN`, `ends WHEN`, and `happens WHEN` (a milestone, which takes no days);
- `is N% complete` (100% draws the task done, less draws it active), and `is deleted`;
- `is colored in FILL` or `is colored in FILL/OUTLINE` (also `coloured`) colors the bar, over
  its completion's colors;
- `links to [[url]]` is the task's link (PUML-7).
- `on {resource}`, `displays on same row as`, and `pauses` are warnings.

`then [Task] ...` starts the task at the end of the task before it. `[A] -> [B]` starts `B` at
the end of `A`; a `->` in a name (`[A -> B]`) is text. The links between tasks are not drawn, so
the look of one (`-[#red]->`, `starts at [A]'s end with blue dotted link`) is read and dropped.
`-- Name --` starts a section. `note bottom` ... `end note` and `Label on first column` are
warnings.

## PGANTT-3 Placing

`WHEN` is a date (`2026-01-05`, `2026/01/05`, `the 5th of january 2026`, `5 jan 2026`, or
`january 5th, 2026`, with an optional `at`, `on`, or `the`; a month is its name or three letters
or more of it, and a year alone, a year and month, or a time of day is a bad date),
`D+N` (days after the project's start), `[X]'s start` or `[X]'s end`, or
`N days after|before [X]'s end|start`. An `ends` date is the task's last day. A task with a
start and a duration ends that many open days later, a task with an end and a duration starts
that many open days earlier, and a task with neither starts at the project's start; the
duration defaults to one day. A start on a closed day moves to the next open day.
`Project starts DATE` sets the project's start; with none, it is the earliest date written,
and with no dates the axis counts days from 1. A task that refers to a task no line names, or
whose references form a cycle, is an error and is not drawn.

## PGANTT-4 Calendar and axis

`saturday are closed` (any weekdays, singular or plural), `DATE is closed`, and
`DATE to DATE are closed` close days, which durations skip and the chart shades; `... is
open` opens them again. `printscale` (or `projectscale`, `ganttscale`) `daily`, `weekly`,
`monthly`, `quarterly`, or `yearly` sets the axis ticks; `zoom N` and `with ...` after it (`with week
numbering from 1`) are warnings. `today is DATE` (or `today is N days
after start`) marks that day; without it no day is marked.

`DATE is colored in C`, `DATE to DATE are colored in C`, `DATE and N days are colored in C` (N
days after the date too), `then N days are colored in C` (after the days the line before
colored), `saturday are colored in C` (any weekdays), and `today is ... and is colored in C`
color days behind the bars, over a closed day's shade, at half strength so the names over them
can be read. A day's own color wins over its weekday's. `... are named [NAME]` is a warning.
Lines close, open, and color at most 10,000 days in total. Text output has no colors.

## PGANTT-5 Diagnostics

A line that is not a Gantt statement, a clause that cannot be read, a bad date, a `then N days`
with no colored days before it, and a task that cannot be placed are errors. A clause's error
says what it may be (`` expected a length such as `lasts 5 days` ``) or which one it is like. Text
after a color or a scale is an error, and an unknown color is a warning. Test:
`text_after_a_color_or_scale_is_reported`.
