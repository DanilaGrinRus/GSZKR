# Example patches

Not applied in the build of this branch. Each applies on top of `patches/node.patch`.

## `peers-do-not-continue-point.patch`

grin-rfcs#96 §6: a client should check that peers continue its history point.
This node already follows no chain without the point: it simply does not sync.
The patch makes that visible.

A peer answers a header request only from a header it shares with the asker.
A node that started from a point holds no headers below it, so a peer that
claims more work and answers with no headers holds none of ours: it does not
continue our chain. The patch logs a warning for each such peer, and an error
once three of them have come and no peer has continued the chain. Only for a
node that started from a point; one that synced from genesis is not affected.
It only logs; it bans no one and changes nothing in sync.

Apply in `upstream/grin-wallet/grin`:

```sh
git apply ../../../patches/examples/peers-do-not-continue-point.patch
```
