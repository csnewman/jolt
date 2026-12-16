# Inter

The `.otf` files here are Inter 3.019, copied unmodified by `scripts/sync-upstream.sh` from the
JetBrains Runtime (`lib/fonts/`) that the intellij-community build uses: the copy IntelliJ renders
its UI with. IntelliJ's New UI uses Inter at 13 for its UI text on every platform
(`LafManagerImpl.useInterFont`). The runtime carries Regular, Italic, SemiBold and SemiBold Italic.
The Inter 4 copy in intellij-community's jewel module has different glyphs and advances, so it would
not measure or look like IntelliJ's text.

Copyright (c) 2016-2020 The Inter Project Authors (https://github.com/rsms/inter).
The font is licensed under the SIL Open Font License, Version 1.1: see `OFL.txt`, copied from the
font's official repository. It is not covered by Jolt's Apache 2.0 license. Don't modify or subset
these files.
