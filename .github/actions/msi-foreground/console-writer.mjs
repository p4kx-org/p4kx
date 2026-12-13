// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import process from 'node:process';

// A write can block synchronously on a Windows runner pipe.
process.stdout.on('error', () => process.exit(1));
process.stderr.on('error', () => process.exit(1));
process.on('message', ({ stream, bytes }) => {
  process[stream].write(bytes, error => {
    if (error) process.exit(1);
    if (process.connected) process.send('written');
  });
});
