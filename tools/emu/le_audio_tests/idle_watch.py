"""The idle watch for saved LE Audio devices (Discussion #834).

LE Audio headphones never connect to the PC by themselves: when turned on,
they advertise a targeted announcement, and the PC connects. BlueCaster
(--listen-idle) starts the stack, watches with a quiet scan, and connects
only a device that asks to: a targeted announcement does, a general one
(headphones in use with a phone, or only advertising) does not. With
--privacy the sink advertises a new RPA, which the watch must resolve
through the bond of the first run.
"""

import re

from .case import Case

CONFIG = r'LC3 48000 Hz 10 ms 155 octets, 2 channel\(s\) over 1 CIS'

CASES = [
    Case('idle-watch-targeted', 'stereo', CONFIG, sink_args=['--targeted-announcement'],
         bluecaster_args=['--listen-idle'], tags=('idle-watch',), duration=6),
    Case('idle-watch-privacy', 'stereo', CONFIG, sink_args=['--privacy', '--targeted-announcement'],
         bluecaster_args=['--listen-idle'], tags=('idle-watch',), duration=6, bond_first=True),
    Case('idle-watch-general', 'stereo', CONFIG, bluecaster_args=['--listen-idle'],
         expect_error=r'The device did not ask to connect'),
]


def check(case, ctx):
    if 'idle-watch' not in case.tags:
        return []
    log = ctx['bluecaster_log']
    if not re.search(r'Listening while idle: Listening.*asks to connect again.*'
                     r'The device asked to connect, connecting', log, re.S):
        return ['BlueCaster did not see the device ask to connect before connecting']
    return []
