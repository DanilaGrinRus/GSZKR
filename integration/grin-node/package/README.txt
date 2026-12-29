A Grin node that starts from the proven point 4,169,700 and hands it to wallets. Test build.

  mkdir data && cd data
  ../grin-gszkr server config
  # in grin-server.toml, under [server]:
  #   history_point_listen = "127.0.0.1:3425"     nobody gets the point without this line
  #   run_tui = false                             for a server without a screen
  ../grin-gszkr server run

A new folder is needed. The node checks the built-in point at every start. It follows the headers at
once and loads the state of the chain when the peers offer one that is newer than the point. For
4,169,700 that is from block 4,174,560, about 1 January 2027. To begin from another point:
history_point = "/path/POINT.gszkr" under [server].
Source, patches and limits: https://github.com/DanilaGrinRus/GSZKR/tree/station-3.2.0/integration/grin-node
Grin is Apache-2.0, copyright of The Grin Developers. The patches are MIT or Apache-2.0.
