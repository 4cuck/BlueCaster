---
title: Clean-room policy (developer note)
layout: default
nav_exclude: true
english_only: true
---

# Clean-room policy

BlueCaster is licensed under Apache-2.0 / MIT. Sometimes the only description of what a
chip expects is GPL-licensed source. This page sets the rules for learning
from such sources without letting anything from them into BlueCaster.

## What may be learned

Only observable facts about the hardware or the wire:

- which interface or endpoint carries what
- command codes and sizes
- the order of steps
- what the chip answers

For each fact:

1. Write it down in our own words.
2. Note its source.
3. Mark it as one of: a fact, a design choice of that source, or our own hypothesis.

## What may never be taken

- code, in any language, including a translation
- structure: function layout, state machines, names, the split into files
- comments or other text, pasted or paraphrased line by line

## Fact sheets stay outside the repository

- Fact sheets are kept privately, outside this repository, and are never committed.
- Nothing in the repository describes or cites such a source. This covers code,
  comments, documentation, commit messages, pull requests and release notes.
- The code is written from the fact sheet, never from the source.

## Vendor values and undocumented commands

- Vendor-specific values (register addresses, magic values, undocumented
  command codes) never appear in the code. The tester enters them under
  Developer > Adapters.
- An undocumented command or register write stays in its own module. That module is:
  - **opt-in**: off while its field is empty
  - **limited to its vendor**
  - **reversible**: clear the field, then restart or reboot
- Logs from these experiments carry only results and counts, never
  addresses, keys or device paths.

### Exception: headphone control messages

The rule above protects adapters: a wrong register write can leave
the adapter unusable until a reboot. Headphone control messages are a
different case.

- They are the same messages the headphones' own app sends, such as a request
  for the battery level or a change to noise control.
- If every user had to type these values, nobody would use the feature. For that
  reason, the values may appear in the code.
- The rest of the rule still applies. The feature:
  - lives in its own module
  - works only with that vendor's headphones
  - can be turned off
- This exception covers headphones' own control messages in general: AirPods,
  and the makers' settings under `vendor/`, such as a sound quality mode.

## Recording it

Whoever works from a fact sheet says so in the pull request. The pull request
names the topic but not the source, so that reviewers know the change was
written under these rules.
