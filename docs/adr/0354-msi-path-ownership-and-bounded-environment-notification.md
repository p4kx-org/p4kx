# MSI PATH ownership and bounded Environment notification

The per-user MSI must preserve the exact existence, Registry string kind and bytes of the user's
PATH across install, repair, upgrade, uninstall and rollback. Native adversarial package checks
show that the standard Environment-row insertion/removal cannot establish that contract. The
private `p4kx-msi-path` adapter fixes the installer identity for both Windows architectures.
The shared `msi-path-guard` library owns one explicit PATH insertion and preserves foreign edits.
The workspace pins the exact library version for the executable and test fixture. `Cargo.lock`
records the registry checksum of the shared package.
The adapter keeps the MSI commands, Registry keys and journal format stable across upgrades.

## Ownership and invocation isolation

A unique preexisting exact entry is borrowed and never removed. An inserted entry carries its
exact before/after proof. With an unchanged after-state, removing it restores the original
existence/type/bytes; after a foreign edit, removal splices only the unique exact owned entry and
one joining separator. Ambiguous duplicate entries fail without changing PATH.
Present values retain their exact terminator tail, including no terminator. Creating an absent
value chooses one explicit NUL-terminated Plain string.

The write-ahead journal binds each operation to ProductCode, the actual MSI PackageCode, declared
predecessor, typed goal and a fresh 256-bit invocation nonce from the operating system random
source (`getrandom::fill`). The captured sequence N identifies receipt N+1; the nonce isolates
separate invocations of the same package, including a later invocation with the same stale N.
Prepare, apply, commit and rollback require that complete binding. Random-source failure and an
all-zero result fail explicitly; there is no clock, counter or identifier fallback.

The safe `winreg` transactional API atomically compares and replaces the raw PATH, ownership,
journal, sequence and active invocation binding in HKCU's explicit 64-bit Registry view. There is no nontransactional
fallback. Actual Registry errors retain their typed original causes. The pure codec checks blob
limits before copying. Native reads check key metadata before winreg's allocation and the returned
value afterward; concurrent native allocation/isolation bounds require runner evidence.
Prepared state changes no PATH; applied state and its proof commit
together. A committed proof remains available to its matching MSI rollback callback if a later
commit action fails. Separate invocations cannot claim that terminal proof.

The private binary WAL uses version 4 and rejects incompatible versions, including versions 1,
2 and 3. Prepared, Applied and
Committed bind the entire current owner, including its Borrowed or canonical Inserted claim, to
their original projection. RolledBack carries its source phase and exact observed PATH. One pure
compensation projection derives its complete durable owner, including legitimate borrowed or
reacquired claims. This historical proof does not constrain subsequent foreign PATH edits.

## Invocation reservation and transport

Neutral Reserve captures only the actual ProductCode, actual MSI PackageCode, base sequence N
and a fresh nonce. It atomically reserves that identity before CostInitialize without guessing a
component action, resolved installation folder or predecessor. After CostFinalize and InstallValidate,
Seal fixes exactly one Caller goal, resolved path and fresh predecessor with the same binding.
Repeated or changed seals are rejected. A later bound Prepare requires Sealed, consumes only that
reservation and builds receipt N+1 from the then-live PATH; foreign PATH edits and predecessor
cleanup before Prepare remain observable. Every mutation, including terminal callback no-ops,
refuses a foreign active reservation or cancellation fence. The phase enum owns either a Neutral
identity or the Sealed Caller, so validation and encoding borrow the sealed lease.

The execute sequence clears upgrade properties, runs FindRelatedProducts once, then reserves,
resets the public search property, runs AppSearch, copies its value once into the private captured
property and clears the public value, all before CostInitialize. UI search is suppressed. No early
condition reads component action state. After InstallValidate, affected actions reject RollbackDisabled,
check that a binding was captured and seal Ensure or Remove before InstallInitialize. A component
noop exactly cancels Neutral at the same N. Older modern-package callbacks are all excluded under
UPGRADINGPRODUCTCODE; the fresh downgrade-detected gate excludes reserve/search/seal.

A search miss is an error before InstallInitialize. If an error or hard kill occurs between Reserve
and Capture, there is no captured cleanup authority: PendingReservation remains fail closed for
explicit reserved-only recovery. OnExit never reads or adopts the latest Registry token and never
cancels by Product alone. After capture, matching error/cancel cleanup cancels Neutral or Sealed;
matching receipt rollback remains available after Prepare/Apply/Commit. This pre-transaction gap
changes no PATH, owner, N or terminal WAL.

The canonical binding is `v1|N|product32lowerhex|package32lowerhex|nonce64lowerhex`, at most
154 UTF16 words. Its Registry representation has exactly one NUL. The active Binding lives in
`Software\P4KX-Installer\PathOwnership\Invocation`; separating this small value from the large
WAL key keeps its 310-byte metadata bound meaningful. State, sequence, binding and PATH still
participate in one native transaction and full-image compare-and-replace. Torn or orphan fields
are rejected. Binding is transport, not authority independent of the stored Neutral or Sealed reservation.

Cancelling an unprepared reservation retains its exact binding as a cleanup-only fence at the
same N. Only the matching repeated cancel or rollback may become a no-op; Prepare, Apply and
Commit cannot reactivate it. A new reservation atomically replaces this fence with a fresh nonce.
No missing-state or product-only success is inferred.

Pending reservations fail closed by default. Explicit `recover-reserved` requires the exact
previous binding and replaces only its nonce through compare-and-replace. Product, Package, phase,
any sealed goal and predecessor, N, owner, terminal journal and live PATH remain unchanged. Recovery cannot
reclaim a cancellation fence or Prepared/Applied journal; only active Reserved state is recoverable. If old Prepare wins the race, recovery
fails; if recovery wins, stale callbacks fail. No timeout or guessed process-liveness authority
is used.

The private EXE supports identity-only Reserve, captured-binding Seal and phases, explicit reserved
recovery and the fixed notification. Standard MSI AppSearch transport, actual SummaryInformation PackageCode
binding and major-upgrade callback exclusion are checked in the compiled MSI tables. Native lifecycle
evidence must pass before release activation; pure/source checks do not establish those runtime facts.

## Approved notification exception

The owner approved a single Windows notification module. The original reviewed candidate had
SHA-256 `914C5378C5DFDB25939EB126BB8DDD4AE8670DF742FCD9378EE1F7FD1261AA05`.
The shared library carries the same `notification_windows.rs` bytes as the P4KX implementation
with own-process exclusion, SHA-256 `EBCFA0E5481FAD025CBD3CFD73B3E127C5508C7C87D34F1590E8F39AD03E6738`.
The library denies unsafe code and limits its exception to this Windows module. The installer
module forbids unsafe code, including in the Registry implementation.

In P4KX the adapter library, executable and fixture inherit `unsafe_code = "forbid"`.
`cargo xtask lints` checks the workspace policy, lint inheritance and local source files.
Only the DWM module in ADR-0006 has a local exception. Review changes to the notification
module when updating the pinned dependency.

The leaf sends only `WM_SETTINGCHANGE` with wParam zero and a static NUL-terminated UTF16
`Environment` payload. At most 1024 observed top-level windows share one 1500-ms deadline,
including enumeration. Each send uses the remaining deadline, never `HWND_BROADCAST`. The existing
`GetWindowThreadProcessId` call also captures its optional process identifier. A successful nonzero
thread lookup and a matching nonzero current helper PID from safe `std::process::id` identify an
own-process window. The short-lived notifier has no need to refresh its own environment: such a
window receives no message and increments only `Report.excluded_own_process`, separately from
acknowledged, vanished and timed-out recipients. The owner chose this targeted exclusion; other
notification failures remain errors.

Failed lookups retain their immediate native error and cannot authenticate an unchanged PID output.
Unknown or foreign ownership never authorises exclusion; an unproven current-thread recipient is
still rejected. Own-process observations consume the same bounded inventory and deadline. The PID
output uses a live writable local value in the already approved leaf, with no additional direct
Win32 function, unsafe leaf or invocation-ownership authority.

Native errors, zero without a native detail, destroyed windows,
timeouts and incomplete enumeration remain distinct. A partial notification is an error, not a
success claim. The synchronous enumeration callback borrows only a live exclusive bounded
collection for the duration of `EnumWindows`.

## Separate delivery from the PATH transaction

The owner approves a separate, synchronous `notify` operation. It takes no binding or path,
accesses no store and reports incomplete delivery as a nonzero process status. The MSI log
retains that status. Only `P4kxPathNotifyCommit` and `P4kxPathNotifyRollback` use
`Return="ignore"`. Their process results, including launch or delivery failures, cannot
reverse a successful write or mask the transaction result. Commit runs the notifier after
the checked commit. The rollback script executes in reverse order, so the notifier is
scheduled before the checked rollback. The two notifications follow the mutation condition
and can also run when the resulting PATH bytes are unchanged.

All ownership, binding, Registry and transaction actions retain checked returns. Package
verification checks the action types and ordering in the compiled tables. The embedded
helper uses the Windows GUI subsystem to avoid creating a console for each action. The
ordinary command-line programs retain their console subsystem.

## Integration evidence

The opt-in `native-fixtures` feature enables the shared raw Registry operations for the
separately built `p4kx-msi-registry-fixture` Cargo example. It uses the same installer identity
and WAL decoder as the embedded helper. It preserves exact key and value existence, types and
bytes, and rechecks the acknowledged hosted runner and P4KX revision on capture and mutation.
The example stays outside release payloads. Its transactional read-back checks require
[separate native evidence](../msi-native-fixture.md) for isolation and allocation bounds.

Pure memory/codec tests establish state transitions and exact-byte preservation. Native signature
compilation establishes type compatibility only. Registry transactions and MSI lifecycle behavior,
including execution of the production notification path, require disposable AMD64 and ARM64 runner
proof; local developer machines execute none of those adapters. A release may use the helper only
after that native package evidence and session-to-receipt transport have been reviewed and passed.
These checks do not establish delivery to individual windows or hung-recipient behavior. A separate
message receiver is optional diagnostic infrastructure, not a release requirement.

The private commands are `notify`, `reserve Product Package`,
`seal ensure Product Package captured predecessor resolvedFolder`,
`seal remove Product Package captured` and the existing bound phase/recovery forms.
Only Reserve and explicit recovery request random data. Seal accepts at most seven arguments;
per-argument, binding and WAL bounds remain enforced. The binding wire stays version 1.
Incompatible WAL versions fail closed; no receipt or ownership migration is inferred from rejected bytes.

The consumer uses its existing native MSI jobs and raw Registry fixture to check maintenance noops,
DISABLEROLLBACK refusal before Seal and an untouched store for blocked downgrades, in addition to
the original raw PATH cases, repair, post-execute rollback, modern upgrades and CPU replacement.
A noop or disabled-rollback cancellation retains the previous terminal sequence, journal binding,
owner and exact raw PATH while leaving a fresh cleanup-only fence. These are new native checks,
not claims that those checks have already passed.

The observer's Snapshot reader runs in a separately supervised capture-only process. Its complete
read, validation, process-observation, wait, copy and output path shares one caller allowance.
Capture is capped at 100 seconds; cleanup reserves at most five seconds from the same original
absolute deadline. A shortened capture never increases the original worker, observer, runner-step
or job allowance. The watchdog signals only its own Snapshot process, not the original diagnostic
parent, worker or installer descendants. Durable unproven stage files precede synchronous leaves
and console progress, so a stalled leaf need not erase its last reached observation stage.
Snapshot return or timeout does not replace the original result, closed journal, final cleanup
and installed-runtime acceptance gates.


Snapshot console forwarding is observation only. The optional Portal progress observer leaves the
existing `OnOutput` replay-after-exit contract unchanged. Only Snapshot enables live forwarding.
Its stdout parser accepts the exact predefined, context-matching unproven worker markers, emits
fresh stage/status markers, and never republishes raw stdout, stderr or installer values. Wrapper
caller, start, input-close, capture, cleanup and return markers identify reached observation
boundaries; they are not installer phases or evidence of native completion. The original parent
continues under its independent source-bound deadline and completion gate.

Capture retains its 100-second maximum and at most five-second cleanup reserve. These loop and
wait allowances do not preempt synchronous process Start, input Close, Kill, Dispose, file writes
or console callbacks. A begin marker without its end identifies the last emitted boundary; it
cannot prove where a runner, API transport or process stalled. Console observations do not enlarge
budgets or grant authority to stop the independent original parent or installer descendants.
