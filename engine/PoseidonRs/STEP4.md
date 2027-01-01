# Step 4: networking

How the fourth step of the port is divided, and how each piece is checked. [PORTING.md](PORTING.md) holds the rules
for every step, and [STEP3.md](STEP3.md) how modules with state meet C++. This file adds what is different here:
threads, time, loss, and input from strangers.

**State:** rounds 0, 1 and 2 are done. N0: the checks of voice packets, the fake network, and the faults it found in
the C++. N1 (messages), N2 (packets) and N4 (services) were ported in round 1. N3 (sessions), N5 (voice) and N6 (rules)
were ported, independently reviewed, and merged in round 2. Next is real-game multiplayer testing.

## What the 58,000 lines are

| | Lines | What happens to them |
|---|---|---|
| Ported in this step | 24,000 | The pieces below |
| Server, client and message classes | 27,500 | Step 5. Nearly every function there reads or changes soldiers, vehicles, groups or menus |
| Not used by the game | 7,900 | Not ported, see [below](#not-ported) |

Sizes are lines of C++ with headers, rounded. They include 1,200 lines of voice chat from `Audio/Voice`.

## Pieces and order

| Piece | C++ in `Network` | Size | Rust | Round |
|---|---|---|---|---|
| **N0** Fixes and groundwork | Missing checks of voice packets from others, in C++ and Rust (`vonReadDataPacket`, `VoNJitterBuffer`); the fake network, see [checks](#how-each-piece-is-checked) | – | `Audio`, `Difftest` | 0 |
| **N1** Encoding of messages | `NetworkMsg`, `NetworkMsgContext`, `NetworkMsgFormat`, `WireBounds`: compression of numbers, names and rotations, size of a message, and how much two states differ | 4,300 | `Net/message` | 1 |
| **N2** Packets | `Legacy`: acknowledging, sending again, order, bandwidth, sockets and their two threads | 6,000 | `Net/channel` | 1 |
| **N4** Services | Master server, squad files (XML), list of banned addresses, player numbers, network settings, checksums of files | 4,100 | `Net/service` | 1 |
| **N3** Sessions | `NetTransportNet*`, `RateLimit`: finding games, joining, passwords and versions, splitting of messages, leaving and kicking | 4,900 | `Net/session` | 2 |
| **N5** Voice | `Audio/Voice/{VonApp,VonNet}`: sender, receiver and the server's distribution | 900 | `Audio` | 2 |
| **N6** Rules | `NetworkMissionTransfer`, `NetworkCustomAssets`, `NetworkServerAuth`, `NetworkFileTransfer`, `NetworkServerDispatch`; from the server and client classes: votes, pieces of files, bandwidth per player, urgency of updates, questions about files | 3,700 | `Net/rules` | 2 |

N3 waits for N2. The rest does not depend on each other. A round has at most three porters, and a piece goes in only
after a reviewer who did not write it has compared it with the C++.

### Not in this step

| C++ | Why | When |
|---|---|---|
| `NetworkServer*`, `NetworkClient*`, `NetworkMisc`, `NetworkImpl*`, `Network.cpp`, but for the rules of N6 | Objects of the world, config, menus | step 5 |
| `NetworkMessages`, `NetworkIndices`, and `TransferMsg` of about 30 files in `World` and `AI` | Each belongs to a class of the engine | step 5, with the class |
| `NetworkScriptValueCodec` | Values of the script language in C++ | step 5, with the script commands |
| Calls of curl and Opus, `HttpTestRewrite` | Thin; the libraries stay | stay |

### Not ported

Found by following who includes and calls what, starting at the game, the server and the tools:

- About 60 files `NetTransport*` of small functions (5,900 lines). Only tests include them. The game uses its own
  version of each in `NetTransportNet.cpp`, so **these tests say nothing about the game**, and a fix in a helper does
  not reach it. N3 ports what is in `NetTransportNet.cpp`.
- Half of `NetworkMissionTransfer.hpp` and a few functions elsewhere (1,000), also for tests only.
- `RandomJames` (240) and `VonTransport` (190) have no users.
- `Security/Serial`, a check of old CD keys. Player numbers come from `MultiplayerAuth` (N4).

They stay as they are; deleting them is for when the C++ goes.

## What must stay the same

**Every byte that is sent.** C++ and Rust builds have to play together, and with existing servers. That includes
paddings, the order of flags, and numbers in little-endian although some comments in the C++ say otherwise.
And **when** it is sent: which packet goes first, when one counts as lost, and how fast a connection grows.

**Faults are fixed in the C++ first.** Where a packet can make the C++ crash or hang, the C++ is corrected before the
piece is ported, so that Rust is compared with sound code and has no exceptions to list. If one is found
during a port, the porter reports it to the coordinator. A log with an error is not the way to handle a bad packet:
`--strict` would let strangers end the game.

## Files of round 1

Each piece may change only its C++ files and these, so that the pieces do not get in each other's way. The empty files
are there already.

| | N1 | N2 | N4 |
|---|---|---|---|
| Rust | `Net/src/message` | `Net/src/channel` | `Net/src/service` |
| Interface | `Ffi/src/net/message.rs`, `NetMessage.h` | `Ffi/src/net/channel.rs`, `NetChannel.h` | `Ffi/src/net/service.rs`, `NetService.h` |
| Comparison | `ops/message*` | `oracle/net/net_channel.cpp`, its lines in `ops/net.rs` | `ops/service*` |

## Files of round 2

As in round 1. N3 owns all of `NetTransportNet*.cpp/hpp` and `RateLimit.hpp`, also where they route voice; N5 owns
`Audio/Voice/VonApp.*` and `VonNet.hpp`; N6 owns the files of its row in [Pieces and order](#pieces-and-order) and,
inside `#if POSEIDON_USE_RUST`, the lines of the rules in `NetworkServer*.cpp` and `NetworkClient*.cpp`.

| | N3 | N5 | N6 |
|---|---|---|---|
| Rust | `Net/src/session` | `Audio/src/voice/net.rs` | `Net/src/rules` |
| Interface | `Ffi/src/net/session.rs`, `NetSession.h` | `Ffi/src/audio/voice_net.rs`, `VoiceNet.h` | `Ffi/src/net/rules.rs`, `NetRules.h` |
| Comparison | `oracle/net/net_session.cpp`, `FakeNet.*`, the other lines in `ops/net.rs` | `ops/voice_net*` | `ops/rules*` |

## Where the parts meet

- **One narrow seam for N2 and N3.** The engine knows the transport only as `NetTranspClient`, `NetTranspServer` and
  `NetTranspSessionEnum`, made by three functions. With the switch on, these make small C++ classes that hold a Rust
  session. So N2 is not connected alone, and `NetMessage` and `NetChannel` get no C++ shell. The C++ of `Legacy` is
  still built then, for its tests and for the guests on the fake network.
- **Comparing N2 before N3 exists.** `net_channel` plays with connections only: programs without Rust use the classes of
  `Legacy`, programs with it the C interface of N2. In both, some of the other ends are C++. N3 uses
  the same functions for sockets, time and threads.
- **Sockets and time** sit behind the traits `Udp` and `Clock`. `Ffi` implements them with functions from C++, as for
  OpenAL. No new crates.
- **Threads.** C++ keeps making the two threads of each connection, with their priority, and they run Rust. All
  state of a connection has one lock. Rust never calls C++ while it holds it: received messages, finished sends, new
  and lost players are queued, and handed over when the game asks for them, as now.
- **Shutting down** is where the original had deadlocks (`NetServerPeerTeardown.hpp`). Threads are joined without any lock.
- **Voice.** `Net` and `Audio` do not know each other. `Net` hands on voice packets with the player they came from,
  and the shell passes them to `Audio`.
- **Messages.** C++ keeps `NetworkMessage` and the values in it. Rust gets a whole message in one call, not
  one call per number: updates of soldiers are the most frequent thing on the network.
- **JSON.** N4 needs a small reader for the answers of the master server, with the results of cJSON.

## How each piece is checked

As in step 3, scripts of bytes are run by both languages, and the results compared. New:

| Piece | Compared | What this cannot show |
|---|---|---|
| N1 | Bytes of messages of every type with random values; reading them back; damaged and cut-off ones; differences of states as bits | – |
| N2, N3 | **Every packet with its time**, all events, and the state of the connection, on the fake network | Races between threads |
| N2, N3 | **C++ and Rust with each other**, in all four pairings of client and server: everything arrives once, in order | – |
| N2, N3 | Real sockets and threads on one computer, starting and stopping many times, with ThreadSanitizer for the C++ and lots of loss | Routers, Wi-Fi, real distances |
| N4 | Answers and files, whole and damaged; addresses and bodies of requests | The real master server |
| N5 | Packets, sound samples, log | Real microphones |
| N6 | Decisions for random players, votes, roles, paths and pieces of files | The game around them |

**The fake network** is a program that is built twice, with the switch off and on, like the one for OpenGL. In it,
sockets, clock, sleeping and the starting of threads are replaced below both languages. Threads run one at a time and
change only where they wait, so a run is the same every time, and hours of play take a second. The script says what
happens to packets: lost, doubled, late, out of order, damaged, or made up. Several clients can join one server.

It is in `Difftest/oracle/net`. `FakeNet` is the network, and `net_session` plays games on it: a server, a client and
a list of games made by the engine, and up to five guests made of the C++ `Legacy` classes, also in the Rust build.

```bash
cmake --build build/oracle --target PoseidonOracleNet
```

```bash
cargo run --release -p poseidon-difftest -- --net PROGRAM_WITHOUT_RUST --net-rust PROGRAM_WITH_RUST net_
```

`net_calm` has a good connection, `net_rough` a bad one, and `net_hostile` also has someone who makes up packets. They
reach 89% of the lines of `NetChannel.cpp`, 85% of `NetTransportNet.cpp` and 95% of `NetTransportNetEnum.cpp`; the
rest is mostly for Windows or has no users. Changing the weight of a new latency from 0.30 to 0.301 shows up. A
limit of 15 seconds that is 1 ms off does not: the threads look only every few milliseconds. So limits of
time have to be read with care as well.

A lock of Rust must not be held while a thread waits: only one thread runs at a time, and it would wait forever.

**Strangers.** For everything that reads packets there are two more checks: random and damaged packets against the
Rust code, which must neither crash, hang, nor use more memory with each packet; and the same against the C++ with
AddressSanitizer. For N2 and N3 the second is done: 1,200 scripts without a fault, after the corrections.

**In the real game**, after round 2: a server and two clients on one computer, in the four pairings. The tests in
`tests/integration/multiplayer` do much of that, but need the game data. Then a game over the internet with
someone else, with voice.

Each piece also has to pass, as before: the C++ unit tests with the switch on and off, the ported tests,
0 DIFFERENT on three seeds, clippy and rustfmt, and the Windows build on GitHub.

## Known behaviour to keep

N1, encoding of messages:
- With the switch on, `CalculateError` stays in C++ (NetworkMsg.cpp), as do `EncodedMatrix3::DirectionUp` and
  `Direction`, which it uses. `NetworkServer::CalculateError` calls it once per item, and a call into Rust costs more
  than the comparison. The Rust version (`Field::error`, `prs_message_error`) is finished and compared by the message
  ops. Step 5 moves the caller and then compares a whole message in one call.
- The formats for decoding are kept between messages, in a cache that is used only from the main thread. All
  decoding happens there (`NetworkManager::OnSimulate`); a cache that other threads use would need a lock.
- `FLOAT_COMPRESSION` is defined only in NetworkMsg.cpp, so floats are always sent as 4 bytes while sizes count them
  as compressed, and the size of "mostly" floats uses +127 where the encoder uses -127. Kept, as changing either
  changes the protocol.
- Values that cannot be read are 0 in Rust; C++ leaves what was in memory (`DIVERGENCE`).

N4, services:
- `cJSON_Parse` ignores what follows the first value; after a failed heartbeat the server still counts as
  registered; the FNV start value in MultiplayerAuth.cpp lacks its last digit; in XML, `<>` skips to the next `>`.
  All kept.
- `atoi` out of range gives the Linux result everywhere; a double out of the range of int64 gives the smallest int64
  (`DIVERGENCE`).

N2, packets:
- Incoming data has limits that a normal connection stays far below, the same in C++ and Rust: serial numbers above
  `MAX_SERIAL` (0x7f000000) are refused; ordered messages that wait for their predecessor may take 8 MiB, 256 bytes
  more for each, and what comes above that counts as not received and is sent again; at most 4096 urgent messages
  wait before a "ping" gets no answer. A chain of waiting messages is delivered without recursion, in the old order.
- A channel left without an address by a failed reconnect stays open until its owner closes it, and then reports its
  cancelled messages, as in C++. At shutdown, the message being sent is reported before the cancelled ones.
- Kept: a failed reconnect keeps the address it took; `origin` is clamped to the size of the table; acknowledgement
  statistics are truncated to 32 bits; ordered messages are always guaranteed; empty answers to pings are delivered
  without the DUMMY flag; a resend that is cancelled loses "was sent".
- With 0 as `ackWindow` in the settings, C++ does not get past the last entry (`DIVERGENCE`).
- Closing a peer from one of its own callbacks waits for itself, in both.
- The net ops do not print message ids: C++ takes them from one counter for the whole process.

N3, sessions (for the porter; the C++ does this since the corrections before round 2 went on):
- A message in parts may have 65511 bytes, the most that the length in a header can describe, and 4096 parts. What is
  longer is dropped up to its closing part, and the messages after it arrive (`MessageParts`).
- A player who reconnects keeps the parts that have arrived (`moveSupport`). The server agrees when the player was not
  heard for `RECONNECT_SILENCE`, or asks from the same address, and when the new address is no other player's. The
  game itself never reconnects.
- A server that is going away does not open its port again.
- `rcvCs` of the server may be entered inside `usrCs`, not the other way round.
- Rust channels use monotonic ids rather than pointer addresses; after a rapid disconnect and reconnect from the same
  address, stale queued messages for the previous channel are dropped rather than reattributed.

N5, voice:
- `VoNSystem` and `VoNDataPacket` layout stay in C++; codec and microphone stay in C++ through function tables.
- All `prs_von_client_*` calls are serialized under `_replayerLock`, with notes and callbacks executed after releasing
  the lock.

N6, rules:
- The 46 test-only helpers in `NetworkMissionTransfer.hpp` stay unported (listed in `Net/src/rules/mod.rs`).
- `NetworkClient::RequestMissingMissionRawSegments` and `NetworkClient::GetTransferStats` query the Rust receiver handle
  under `POSEIDON_USE_RUST`.
- `Votings::Check` copies and removes a satisfied vote before invoking the apply callback.
