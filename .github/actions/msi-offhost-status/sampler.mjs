// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import process from 'node:process';

import { createFileSampler, createSampleResponder } from './sample.mjs';
import { PULSE_LIMIT } from './status.mjs';

let respond;
let previous = 0;
process.on('message', (message) => {
  if (!respond && message?.kind === 'bind') {
    respond = createSampleResponder(createFileSampler(message.identity), (result) => {
      if (process.connected) process.send(result, () => {});
    });
  } else if (respond && message?.kind === 'observe' &&
      Number.isInteger(message.sequence) && message.sequence > previous && message.sequence <= PULSE_LIMIT) {
    previous = message.sequence;
    respond(previous);
  }
});
process.on('disconnect', () => process.exit(0));
