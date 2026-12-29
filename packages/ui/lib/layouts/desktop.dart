part of '../ui.dart';

Widget _desktop(
  BuildContext c,
  Luma l,
  Slot page,
  ValueChanged<Slot> open,
) => Column(
  children: [
    Expanded(
      child: Row(
        children: [
          SizedBox(
            width: c.large ? c.tokens.largeRail : c.tokens.rail,
            child: ListView(
              padding: EdgeInsets.all(c.tokens.railInset),
              children: [
                Padding(
                  padding: EdgeInsets.symmetric(
                    vertical: c.tokens.spaceXl,
                    horizontal: c.tokens.spaceM,
                  ),
                  child: Row(
                    children: [
                      Icon(
                        Icons.graphic_eq,
                        size: c.tokens.brandIcon,
                        color: c.colors.primary,
                      ),
                      c.gap,
                      Flexible(child: Text(appName, style: c.headline)),
                    ],
                  ),
                ),
                for (final s in destinations)
                  ListTile(
                    contentPadding: EdgeInsets.symmetric(
                      horizontal: c.tokens.railInset,
                    ),
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(c.tokens.railRadius),
                    ),
                    selected:
                        (page == Slot.appearance ? Slot.settings : page) ==
                        s.$1,
                    selectedTileColor: c.colors.surfaceContainer,
                    leading: s.$1 == Slot.settings
                        ? _settingsIcon(c, l, s.$3)
                        : Icon(s.$3),
                    title: Text(s.$2),
                    onTap: () {
                      final shell = c.findAncestorStateOfType<_ShellState>();
                      if (shell == null) {
                        open(s.$1);
                      } else {
                        shell.select(s.$1);
                      }
                    },
                  ),
                _eqLink(
                  l,
                  ListTile(
                    contentPadding: EdgeInsets.symmetric(
                      horizontal: c.tokens.railInset,
                    ),
                    leading: Icon(Icons.equalizer),
                    title: const Text('Equalizer'),
                    onTap: () => open(Slot.eq),
                  ),
                ),
              ],
            ),
          ),
          VerticalDivider(width: c.tokens.hairline),
          Expanded(
            child: KeyedSubtree(
              key: PageStorageKey(page),
              child: l.block(page),
            ),
          ),
          VerticalDivider(width: c.tokens.hairline),
          SizedBox(
            width: c.large ? c.tokens.largeSide : c.tokens.side,
            child: _withLyrics(
              l,
              (feature) => feature?.on != true
                  ? l.block(Slot.queue)
                  : DefaultTabController(
                      length: 2,
                      child: Column(
                        children: [
                          const TabBar(
                            isScrollable: true,
                            tabs: [
                              Tab(text: "Queue"),
                              Tab(text: "Lyrics"),
                            ],
                          ),
                          Expanded(
                            child: TabBarView(
                              children: [
                                l.block(Slot.queue),
                                l.block(Slot.lyrics),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
            ),
          ),
        ],
      ),
    ),
    Divider(height: c.tokens.hairline),
    Padding(
      padding: EdgeInsets.all(c.tokens.spaceM),
      child: Row(
        children: [
          Expanded(child: l.block(Slot.mini)),
          c.gap,
          Expanded(
            child: watch(l.api.playback, (p) => l.parts.seekBar(c, l, p)),
          ),
          c.gap,
          _eqLink(l, action('Equalizer', Icons.equalizer, () => open(Slot.eq))),
          action('Queue', Icons.queue_music, () => open(Slot.queue)),
          watch(
            l.api.outputs,
            (o) => o.available.length < 2
                ? const SizedBox.shrink()
                : PopupMenuButton<String>(
                    tooltip: 'Output',
                    icon: Icon(Icons.headphones),
                    initialValue: o.selected,
                    onSelected: (id) => send(
                      c,
                      l.cmd.selectOutput(commandId: l.id, outputId: id),
                    ),
                    itemBuilder: (_) => [
                      for (final output in o.available)
                        PopupMenuItem(
                          value: output.id,
                          child: Text(output.name),
                        ),
                    ],
                  ),
          ),
        ],
      ),
    ),
  ],
);
