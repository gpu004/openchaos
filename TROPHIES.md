# Trophies

I filed these 130 reports in 31 open-source projects from [gpu004](https://github.com/gpu004) between
April and December 2026, and 66 of them are fixed. The statuses are from 25 December 2026, so follow a
link for the current one. "Fix in review" means that a pull request for it is open.

I didn't find any of these with openchaos. Where a report says how I found the bug, it was most often a
property test written with [Hegel](https://hegel.dev).

| Project | Reports | Fixed |
| --- | ---: | ---: |
| [nvke](#nvke) | 26 | 2 |
| [breakscale](#breakscale) | 14 | 13 |
| [gvisor](#gvisor) | 12 | 0 |
| [rift](#rift) | 11 | 11 |
| [router](#router) | 11 | 9 |
| [t3code](#t3code) | 8 | 7 |
| [tar-rs](#tar-rs) | 4 | 0 |
| [dial9](#dial9) | 4 | 2 |
| [torch_tpu](#torch_tpu) | 4 | 3 |
| [alchemy](#alchemy) | 3 | 3 |
| [crane](#crane) | 3 | 0 |
| [celld](#celld) | 3 | 0 |
| [simd-json](#simd-json) | 3 | 3 |
| [eve](#eve) | 3 | 3 |
| [pingora](#pingora) | 2 | 0 |
| [codspeed](#codspeed) | 2 | 0 |
| [monty](#monty) | 2 | 1 |
| [knip](#knip) | 2 | 2 |
| [ip-lookup](#ip-lookup) | 1 | 1 |
| [fuser](#fuser) | 1 | 1 |
| [s3collections](#s3collections) | 1 | 0 |
| [popcorn-cli](#popcorn-cli) | 1 | 1 |
| [hegel](#hegel) | 1 | 1 |
| [hegel-go](#hegel-go) | 1 | 1 |
| [hegel-rust](#hegel-rust) | 1 | 1 |
| [GeoGauss](#geogauss) | 1 | 0 |
| [kgateway](#kgateway) | 1 | 0 |
| [vhost](#vhost) | 1 | 0 |
| [codex](#codex) | 1 | 0 |
| [rivet-durable-streams](#rivet-durable-streams) | 1 | 0 |
| [slatedb](#slatedb) | 1 | 1 |

## nvke

[github.com/dsx-ai-factory/nvke](https://github.com/dsx-ai-factory/nvke)

- [#2470](https://github.com/dsx-ai-factory/nvke/issues/2470): nvkectl sitespec accepts duplicate node IPv6 addresses in different string formats (fix in review)
- [#2471](https://github.com/dsx-ai-factory/nvke/issues/2471): nvkectl sitespec accepts cluster and node names longer than 63 characters (fix in review)
- [#2472](https://github.com/dsx-ai-factory/nvke/issues/2472): nvkectl generate sitespec fails on CSV files with a UTF-8 BOM and quoted first header (fix in review)
- [#2473](https://github.com/dsx-ai-factory/nvke/issues/2473): nvke-os-image-check double-brackets an IPv6 host when the port is omitted (fix in review)
- [#2474](https://github.com/dsx-ai-factory/nvke/issues/2474): NormalizeEndpoint accepts incomplete host:port values (fix in review)
- [#2475](https://github.com/dsx-ai-factory/nvke/issues/2475): ProvisionedMachine HostSelector with empty string value matches hosts lacking the label (fixed)
- [#2476](https://github.com/dsx-ai-factory/nvke/issues/2476): Provisioned host counts are wrong when the CAPI and infrastructure cluster names differ (fix in review)
- [#2477](https://github.com/dsx-ai-factory/nvke/issues/2477): A host claim from a same-named cluster in another namespace is classified as stale (fix in review)
- [#2478](https://github.com/dsx-ai-factory/nvke/issues/2478): strictyaml.Decode / localbundle.New silently overwrites colliding YAML key types (e.g. true vs "true") (fixed)
- [#2479](https://github.com/dsx-ai-factory/nvke/issues/2479): node-agent flushStatus overwrites NodeStatus from a pre-execution snapshot and drops concurrent updates (open)
- [#2480](https://github.com/dsx-ai-factory/nvke/issues/2480): Finishing a node-agent operation can overwrite newer state on disk (fix in review)
- [#2481](https://github.com/dsx-ai-factory/nvke/issues/2481): PatchAPIServerManifest returns OUTCOME_FAILED_RESTORED even when file rollback fails (fix in review)
- [#2482](https://github.com/dsx-ai-factory/nvke/issues/2482): PatchAPIServerManifest corrupts split-form flags updated to a value starting with '-' (fix in review)
- [#2483](https://github.com/dsx-ai-factory/nvke/issues/2483): PatchAPIServerManifest ignores file permission (mode) changes when content is unchanged (fix in review)
- [#2484](https://github.com/dsx-ai-factory/nvke/issues/2484): PatchAPIServerManifest accepts the same path in files and remove_files and oscillates on retries (fix in review)
- [#2485](https://github.com/dsx-ai-factory/nvke/issues/2485): PatchAPIServerManifest returns OUTCOME_FAILED_RESTORED instead of InvalidArgument for invalid file mode or owner (fix in review)
- [#2486](https://github.com/dsx-ai-factory/nvke/issues/2486): StartEtcdDefrag deletes persisted interrupted defrag state before validating OperationId (fix in review)
- [#2487](https://github.com/dsx-ai-factory/nvke/issues/2487): ReconcileInterruptedStaticPodParks mutates in-memory phase before Persist, causing retries to skip persistence (fix in review)
- [#2488](https://github.com/dsx-ai-factory/nvke/issues/2488): rollout executor does not cascade-rollback under RollbackHaltOnAnyFailure when NodeGuard.PreApply fails and unwinds cleanly (fix in review)
- [#2489](https://github.com/dsx-ai-factory/nvke/issues/2489): rollout cascadeRollback appends duplicate NodeResult on rollback failure, listing the node in both Applied and Failed (fix in review)
- [#2490](https://github.com/dsx-ai-factory/nvke/issues/2490): naming.ValidateNodeNamePrefix accepts whitespace-padded overlong prefixes and non-RFC-1123 characters (fix in review)
- [#2491](https://github.com/dsx-ai-factory/nvke/issues/2491): Retrying an accepted control-plane node deletion returns the last-node error (fix in review)
- [#2492](https://github.com/dsx-ai-factory/nvke/issues/2492): kubeadmconfig v1beta4 extraArgs and volume upserts stop at the first match, leaving trailing duplicates (fix in review)
- [#2493](https://github.com/dsx-ai-factory/nvke/issues/2493): kubeadmconfig.NewJoinConfigFromString consumes the next flag as a value when a flag value is omitted (fix in review)
- [#2494](https://github.com/dsx-ai-factory/nvke/issues/2494): OIDC config builder emits duplicate operator issuer URLs (fix in review)
- [#2495](https://github.com/dsx-ai-factory/nvke/issues/2495): kubeadm config accepts a zero-prefixed Kubernetes major version (fix in review)

## breakscale

[github.com/workersio/breakscale](https://github.com/workersio/breakscale)

- [#122](https://github.com/workersio/breakscale/issues/122): A design with a huge service variation value reports NaN latency (fixed)
- [#123](https://github.com/workersio/breakscale/issues/123): A share link to a design whose partition lists the same connection twice opens as "could not be read" (fixed)
- [#124](https://github.com/workersio/breakscale/issues/124): Readouts print Infinity% for an out-of-range value instead of n/a (fixed)
- [#125](https://github.com/workersio/breakscale/issues/125): A 59-character share link can hold the page for seconds while it opens (fixed)
- [#126](https://github.com/workersio/breakscale/issues/126): A note that is all spaces up to the length limit survives import, then vanishes on the next save (fixed)
- [#127](https://github.com/workersio/breakscale/issues/127): Sharing a design with a node placed absurdly far out fails with "Could not build the link" (fixed)
- [#128](https://github.com/workersio/breakscale/issues/128): Clients wired in a loop with more than one way back freeze the simulation (fixed)
- [#129](https://github.com/workersio/breakscale/issues/129): A pub/sub topic wired into a loop republishes forever and the simulation grinds to a halt (fixed)
- [#130](https://github.com/workersio/breakscale/issues/130): Requests the engine refuses at its 200,000 live-request ceiling are never added to the failure total (fixed)
- [#131](https://github.com/workersio/breakscale/issues/131): Alt+dragging a node quickly drops the copy short of the cursor, and a flick drops it exactly on top of the original (fixed)
- [#132](https://github.com/workersio/breakscale/issues/132): Pressing Delete while holding a node selects the deleted node on release, and the inspector says "1 connection selected" (fixed)
- [#133](https://github.com/workersio/breakscale/issues/133): Lifting a pen off the canvas before it drags leaves every finger touch rejected as a palm (fixed)
- [#134](https://github.com/workersio/breakscale/issues/134): Touching the canvas with a second pointer during a drag stops the drag and makes it impossible to undo (fixed)
- [#160](https://github.com/workersio/breakscale/issues/160): 37 findings in the simulation engine, verifier and share links, in one report (mostly fixed)

## gvisor

[github.com/gvisor/gvisor](https://github.com/gvisor/gvisor)

- [#18616](https://github.com/gvisor/gvisor/issues/18616): netstack: TCP sender never retransmits a lost segment after the peer's window becomes smaller than the segment (open)
- [#18617](https://github.com/gvisor/gvisor/issues/18617): netstack: SO_KEEPALIVE set before connect() never starts the keepalive timer (open)
- [#18618](https://github.com/gvisor/gvisor/issues/18618): netstack: a retransmitted SYN or SYN-ACK reuses the first TSval, so the first RTT sample includes the handshake timeout (open)
- [#18619](https://github.com/gvisor/gvisor/issues/18619): unix sockets: a blocking sendmsg() that waits for buffer space drops its SCM_RIGHTS descriptors (open)
- [#18620](https://github.com/gvisor/gvisor/issues/18620): write(2) on a socket uses SO_RCVTIMEO instead of SO_SNDTIMEO (fix in review)
- [#18621](https://github.com/gvisor/gvisor/issues/18621): POSIX record locks are dropped by execve, unshare(CLONE_FILES) and close_range(CLOSE_RANGE_UNSHARE) (open)
- [#18622](https://github.com/gvisor/gvisor/issues/18622): clear_child_tid is kept across execve (fix in review)
- [#18623](https://github.com/gvisor/gvisor/issues/18623): rseq registration is inherited by a CLONE_VM child (open)
- [#18624](https://github.com/gvisor/gvisor/issues/18624): fork() children do not inherit the scheduling policy, I/O priority or memory policy (fix in review)
- [#18625](https://github.com/gvisor/gvisor/issues/18625): munmap with a length larger than the address space kills the caller with SIGSEGV instead of returning EINVAL (fix in review)
- [#18626](https://github.com/gvisor/gvisor/issues/18626): netstack: IPv6 extension headers of 256 bytes or more give wrong header offsets (open)
- [#18734](https://github.com/gvisor/gvisor/issues/18734): rseq: in a fork() child, cpu_id is stale and critical sections are not aborted (open)

## rift

[github.com/anomalyco/rift](https://github.com/anomalyco/rift)

- [#25](https://github.com/anomalyco/rift/issues/25): `create --name /` treats `/` as a destination (fixed)
- [#26](https://github.com/anomalyco/rift/issues/26): `create --name .trash` produces an unremovable rift (fixed)
- [#27](https://github.com/anomalyco/rift/issues/27): Removing a rift can delete a logical sibling stored inside it (fixed)
- [#28](https://github.com/anomalyco/rift/issues/28): `init` follows a `.git` directory symlink and writes outside the workspace (fixed)
- [#29](https://github.com/anomalyco/rift/issues/29): Leading whitespace in `.git/info/exclude` leaves `.rift` visible (fixed)
- [#30](https://github.com/anomalyco/rift/issues/30): Concurrent same-name creates can both fail and remove the destination (fixed)
- [#31](https://github.com/anomalyco/rift/issues/31): Failed root removal can delete `.rift` while keeping the registry row (fixed)
- [#32](https://github.com/anomalyco/rift/issues/32): Hook stdout breaks `rift shell-init` directory switching (fixed)
- [#33](https://github.com/anomalyco/rift/issues/33): Failed `postremove` leaves the shell inside the moved trash directory (fixed)
- [#34](https://github.com/anomalyco/rift/issues/34): Automatic names fail on the first collision while unused names remain (fixed)
- [#35](https://github.com/anomalyco/rift/issues/35): `remove --children` can fail rollback and strand workspace data (fixed)

## router

[github.com/vllm-project/router](https://github.com/vllm-project/router)

- [#253](https://github.com/vllm-project/router/issues/253): consistent_hash.virtual_nodes has no effect (fix in review)
- [#254](https://github.com/vllm-project/router/issues/254): unhealthy worker load can disable cache affinity (fixed)
- [#255](https://github.com/vllm-project/router/issues/255): re-registering a worker URL leaves stale registry indexes (closed)
- [#256](https://github.com/vllm-project/router/issues/256): overwriting a response ID leaves it in the old user's index (fixed)
- [#257](https://github.com/vllm-project/router/issues/257): deleting the last response leaves a stale user_count (fixed)
- [#258](https://github.com/vllm-project/router/issues/258): Sequence::append_text makes the next token repeat existing text (fixed)
- [#259](https://github.com/vllm-project/router/issues/259): Unicode partial stop sequences panic StopSequenceDecoder (fixed)
- [#260](https://github.com/vllm-project/router/issues/260): request validation accepts top_p = 0 (fixed)
- [#261](https://github.com/vllm-project/router/issues/261): config validation accepts NaN for lower-bound floats (fixed)
- [#262](https://github.com/vllm-project/router/issues/262): repeated Set-Cookie response headers are collapsed (fixed)
- [#263](https://github.com/vllm-project/router/issues/263): PD logprobs use byte offsets for non-ASCII prompt tokens (fixed)

## t3code

[github.com/pingdotgg/t3code](https://github.com/pingdotgg/t3code)

- [#41218](https://github.com/pingdotgg/t3code/issues/41218): ForwardCompatibleOptional leaves own undefined keys, breaking JSON RPC encoding for ServerSettings and ServerConfig (fixed)
- [#41219](https://github.com/pingdotgg/t3code/issues/41219): Checkpoint rollback ("Edit from here" / revert) past a clarifying-question turn leaves the question card and "Waiting for input" badge stuck open (fix in review)
- [#41220](https://github.com/pingdotgg/t3code/issues/41220): message.dispatch is accepted on deleted and archived threads, starting live provider turns on hidden threads (fixed)
- [#41221](https://github.com/pingdotgg/t3code/issues/41221): GitHub repository/PR resolution throws uncaught TypeError: Invalid URL when any remote uses an IPv6 SCP URL or SSH alias rejected by new URL (fixed)
- [#41222](https://github.com/pingdotgg/t3code/issues/41222): thread.merge_back succeeds when the parent (or source) thread is deleted or archived, stranding a transfer and navigating into the dead thread (fixed)
- [#41223](https://github.com/pingdotgg/t3code/issues/41223): Composer @-mention file links with filename punctuation (e.g. C#/Program.cs, docs/R&D/notes.md, icon@2x.png) break after sending (fixed)
- [#41225](https://github.com/pingdotgg/t3code/issues/41225): parseKeybindingShortcut silently compiles trailing-"+" typos (e.g. "mod+", "ctrl+shift+", "mod+++") as "+" shortcuts instead of rejecting them (fixed)
- [#41226](https://github.com/pingdotgg/t3code/issues/41226): parseRemoteRefWithRemoteNames and extractBranchNameFromRemoteRef strip legal Git non-ASCII whitespace (\u00a0, \u3000) from branch names (fixed)

## tar-rs

[github.com/composefs/tar-rs](https://github.com/composefs/tar-rs)

- [#484](https://github.com/composefs/tar-rs/issues/484): Entry::read returns Ok with fewer bytes than size() on a truncated archive (fix in review)
- [#485](https://github.com/composefs/tar-rs/issues/485): entries_with_seek() accepts a truncated archive that entries() rejects (fix in review)
- [#486](https://github.com/composefs/tar-rs/issues/486): append_pax_extensions accepts keys containing '=' that read back as different records (fix in review)
- [#487](https://github.com/composefs/tar-rs/issues/487): Header setters silently store a different value when it doesn't fit the field (fix in review)

## dial9

[github.com/dial9-rs/dial9](https://github.com/dial9-rs/dial9)

- [#1060](https://github.com/dial9-rs/dial9/issues/1060): toolkit: analyze.js Duration and "at" offsets wrong when a trace file has no runtime events (null minTs) (fixed)
- [#1061](https://github.com/dial9-rs/dial9/issues/1061): trace_analysis: saturated workers report ~0% active (active spans only emitted on Unpark→Park) (fix in review)
- [#1062](https://github.com/dial9-rs/dial9/issues/1062): Decoder hardening from #681 was reverted by #680: TimestampReset runs overflow the stack, try_for_each_event timestamp add overflows again (fix in review)
- [#1063](https://github.com/dial9-rs/dial9/issues/1063): decode_all aborts on an 18-byte trace: unchecked frame_count in decode_stack_pool_frame allocates 32 GiB (fixed)

## torch_tpu

[github.com/google-pytorch/torch_tpu](https://github.com/google-pytorch/torch_tpu)

- [#5671](https://github.com/google-pytorch/torch_tpu/issues/5671): view_decomposition: IndexError for 0-d view with non-zero storage offset (fixed)
- [#5672](https://github.com/google-pytorch/torch_tpu/issues/5672): view_decomposition: strided view with trailing size-1 dim gets a base larger than its storage (fixed)
- [#5673](https://github.com/google-pytorch/torch_tpu/issues/5673): align_jagged_to_multiple drops lengths of jagged NestedTensors with holes (fixed)
- [#5674](https://github.com/google-pytorch/torch_tpu/issues/5674): view_decomposition: NotImplementedError for input views on Dynamo dynamic recompile (independent storage-offset symbol) (closed as stale)

## alchemy

[github.com/alchemy-run/alchemy](https://github.com/alchemy-run/alchemy)

- [#2398](https://github.com/alchemy-run/alchemy/issues/2398): tarGzipDirectory truncates non-ASCII file names longer than 100 UTF-8 bytes (corrupt Railway Docker context) (fixed)
- [#2399](https://github.com/alchemy-run/alchemy/issues/2399): redactStream leaks the tail of a secret when a shorter secret is its prefix and a chunk ends between them (fixed)
- [#2400](https://github.com/alchemy-run/alchemy/issues/2400): Deploy engine cost is quadratic in resource count (converge rebuilds outputs per resource; computeDownstream all-pairs scan) (fixed)

## crane

[github.com/bloomberg/crane](https://github.com/bloomberg/crane)

- [#134](https://github.com/bloomberg/crane/issues/134): crane-stm: blocked `or_` never wakes if its second branch wrote a variable its first branch read (fix in review)
- [#135](https://github.com/bloomberg/crane/issues/135): crane-stm: `or_` commits its second branch after the first has become able to run (fix in review)
- [#136](https://github.com/bloomberg/crane/issues/136): crane-stm: exception caused by an inconsistent read escapes `atomically` (fix in review)

## celld

[github.com/denoland/celld](https://github.com/denoland/celld)

- [#321](https://github.com/denoland/celld/issues/321): `cron::next_after` returns a timestamp before `after_ms` at `i64::MAX` (open)
- [#322](https://github.com/denoland/celld/issues/322): `wake::parse_entry_key` rejects the key `entry_key` writes for year 10000 (open)
- [#323](https://github.com/denoland/celld/issues/323): `0 0 L-2W * *` matches twice in August 2026 (open)

## simd-json

[github.com/simd-lite/simd-json](https://github.com/simd-lite/simd-json)

- [#489](https://github.com/simd-lite/simd-json/issues/489): Serializing NaN or ±infinity emits bogus finite numbers (2.696539702293474e308) that can't be parsed back (fixed)
- [#490](https://github.com/simd-lite/simd-json/issues/490): Value deserializers reject zero-element tuple variants: {"T":[]} fails with "invalid type: unit value" (fixed)
- [#491](https://github.com/simd-lite/simd-json/issues/491): to_owned_value/to_borrowed_value are O(n²) on objects with a repeated key (2 MB input takes 0.7 s) (fixed)

## eve

[github.com/vercel/eve](https://github.com/vercel/eve)

- [#3250](https://github.com/vercel/eve/issues/3250): Task and operation IDs collide for distinct inputs containing NUL bytes (fixed)
- [#3251](https://github.com/vercel/eve/issues/3251): OpenAPI tool name exceeds the 64-character provider limit after a collision (fixed)
- [#3252](https://github.com/vercel/eve/issues/3252): Self-modification accepts branch names that Git rejects (fixed)

## pingora

[github.com/cloudflare/pingora](https://github.com/cloudflare/pingora)

- [#1063](https://github.com/cloudflare/pingora/issues/1063): range_header_filter ignores Range when the range count equals max_multipart_ranges (fix in review)
- [#1064](https://github.com/cloudflare/pingora/issues/1064): HeaderSerde round-trip drops HTTP version and custom reason phrase (fix in review)

## codspeed

[github.com/CodSpeedHQ/codspeed](https://github.com/CodSpeedHQ/codspeed)

- [#364](https://github.com/CodSpeedHQ/codspeed/issues/364): Negative numeric walltime durations are accepted (fix in review)
- [#368](https://github.com/CodSpeedHQ/codspeed/issues/368): exec-harness: benchmark URI built from pre-truncation name (fix in review)

## monty

[github.com/pydantic/monty](https://github.com/pydantic/monty)

- [#388](https://github.com/pydantic/monty/issues/388): Equal values hash differently, breaking dict/set lookup (1, True, 1.0; sys.version_info vs tuple) (fixed)
- [#1053](https://github.com/pydantic/monty/issues/1053): Results under MAX_FRAME_LEN that exceed the host decode budget kill the session as a protocol violation (fix in review)

## knip

[github.com/webpro-nl/knip](https://github.com/webpro-nl/knip)

- [#2132](https://github.com/webpro-nl/knip/issues/2132): GitHub Actions plugin resolves the wrong directory when `working-directory` is nested under the `actions/checkout` `path` (fixed)
- [#2133](https://github.com/webpro-nl/knip/issues/2133): `@knip/create-config` doesn't detect pnpm workspaces when `pnpm-workspace.yaml` has CRLF line endings (or a comment/trailing space after `packages:`) (fixed)

## ip-lookup

[github.com/amodm/ip-lookup](https://github.com/amodm/ip-lookup)

- [#23](https://github.com/amodm/ip-lookup/issues/23): v6_compress changes compressed IPv6 addresses ending in ffff (fixed)

## fuser

[github.com/cberner/fuser](https://github.com/cberner/fuser)

- [#758](https://github.com/cberner/fuser/issues/758): simple example: mkdir, rmdir and rename do not update the parent directory's link count (fixed)

## s3collections

[github.com/DamianB-BitFlipper/s3collections](https://github.com/DamianB-BitFlipper/s3collections)

- [#5](https://github.com/DamianB-BitFlipper/s3collections/issues/5): lru.Set does not default zero timestamps and overwrites Unix epoch timestamps (open)

## popcorn-cli

[github.com/gpu-mode/popcorn-cli](https://github.com/gpu-mode/popcorn-cli)

- [#68](https://github.com/gpu-mode/popcorn-cli/issues/68): truncate panics for max_len values below 3 (fixed)

## hegel

[github.com/hegeldev/hegel](https://github.com/hegeldev/hegel)

- [#116](https://github.com/hegeldev/hegel/issues/116): Go: hegel.Test drops the run error message (health checks, flaky tests) and fails silently (fixed)

## hegel-go

[github.com/hegeldev/hegel-go](https://github.com/hegeldev/hegel-go)

- [#133](https://github.com/hegeldev/hegel-go/issues/133): CGO_ENABLED=0 fails to link on macOS arm64 with duplicate _cgo_init (fixed)

## hegel-rust

[github.com/hegeldev/hegel-rust](https://github.com/hegeldev/hegel-rust)

- [#477](https://github.com/hegeldev/hegel-rust/issues/477): encode_failure / serialize_choices emit payloads that decode rejects past MAX_CLONE_DEPTH (fixed)

## GeoGauss

[github.com/iDC-NEU/GeoGauss](https://github.com/iDC-NEU/GeoGauss)

- [#2](https://github.com/iDC-NEU/GeoGauss/issues/2): Lost update under RR/SI (both overlapping increments COMMIT, row +1) and startup SIGSEGV with 64 merge + 64 commit workers that exits 0 (open)

## kgateway

[github.com/kgateway-dev/kgateway](https://github.com/kgateway-dev/kgateway)

- [#14869](https://github.com/kgateway-dev/kgateway/issues/14869): Route delegation: child RegularExpression path can match requests outside the parent's PathPrefix (fix in review)

## vhost

[github.com/modal-labs/vhost](https://github.com/modal-labs/vhost)

- [#15](https://github.com/modal-labs/vhost/issues/15): vhost-user-backend: dirty log is dropped for regions installed after SET_LOG_BASE (open)

## codex

[github.com/openai/codex](https://github.com/openai/codex)

- [#54496](https://github.com/openai/codex/issues/54496): OS discovery (lsb_release/dpkg-query/getconf) still runs 3x per process after #47038, twice concurrently inside Tokio polls (open)

## rivet-durable-streams

[github.com/rivet-dev/rivet-durable-streams](https://github.com/rivet-dev/rivet-durable-streams)

- [#16](https://github.com/rivet-dev/rivet-durable-streams/issues/16): JSON append/read changes 1801439850948199.0 (fix in review)

## slatedb

[github.com/slatedb/slatedb](https://github.com/slatedb/slatedb)

- [#2051](https://github.com/slatedb/slatedb/issues/2051): `SequenceTracker` accepts an update inside the interval after deserialization (fixed)
