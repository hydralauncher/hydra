# umu-launcher

Hydra's Linux packages distribute the unmodified official umu-launcher 1.4.4
zipapp as `umu-run`, beside the Hydra executable (`binaries/umu/umu-run` in
the repository). It is the `umu/umu-run` file of the release asset
`umu-launcher-1.4.4-zipapp.tar`, SHA-256
d0005a58602041229cc467dab03dc0c0b9e8cce09a8145b16b7683244cf17804. Hydra runs
it as a separate program.

umu-launcher is licensed under the GNU General Public License version 3. The
accompanying LICENSE contains it; the same text is inside the zipapp at
`umu_launcher-1.4.4.dist-info/licenses/LICENSE`.

- Project: https://github.com/Open-Wine-Components/umu-launcher
- Release: https://github.com/Open-Wine-Components/umu-launcher/releases/tag/1.4.4
- Corresponding source: https://github.com/Open-Wine-Components/umu-launcher/tree/1.4.4
  (with the `subprojects/` submodules at the commits that tag pins)
- Source archive (without the submodules): https://github.com/Open-Wine-Components/umu-launcher/archive/refs/tags/1.4.4.tar.gz

The zipapp is a zip archive of Python source files. Besides umu-launcher, it
holds these libraries, each with its original license text in the zipapp's
`*.dist-info/` folders (`unzip -l umu-run` lists them):

- python-xlib 0.33, LGPL-2.1-or-later: https://github.com/python-xlib/python-xlib/tree/0.33
- urllib3 2.7.0, MIT: https://github.com/urllib3/urllib3/tree/2.7.0
- six 1.17.0, MIT: https://github.com/benjaminp/six/tree/1.17.0
- truststore 0.10.4, MIT: https://github.com/sethmlarson/truststore/tree/v0.10.4
- vdf 3.4 (in `umu/vdf/`), MIT: https://github.com/ValvePython/vdf/tree/v3.4.
  The zipapp has no license file for it, so its license follows:

```
Copyright (c) 2015 Rossen Georgiev <rossen@rgp.io>

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies
of the Software, and to permit persons to whom the Software is furnished to do
so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Source offer

Hydra conveys `umu-run` under section 6(d) of the GPL version 3: the
Corresponding Source is available at the links above, next to the place
Hydra is downloaded from, at no further charge. If those links stop working,
Los Broxas will provide the Corresponding Source of umu-launcher 1.4.4 and
the libraries above to anyone who asks, at no charge beyond the cost of
delivery, for as long as Hydra distributes this version of `umu-run` and for
at least three years after that. Ask through the issue tracker of Hydra's
source repository, https://github.com/hydralauncher/hydra/issues.

Keep this notice and the source references in sync when changing
binaries/umu/umu-run (its version and hash are also pinned in
crates/hydra-epic/data/epic-linux-runtime-manifest.json, `UMU_VERSION` in
crates/hydra-epic/src/linux.rs and `BUNDLED_VERSION` in
crates/hydra-launch/src/umu_updater.rs).
