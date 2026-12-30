import 'package:flutter/semantics.dart' show CustomSemanticsAction;
import 'package:app_api/app_api.dart';
import 'package:app_api/brand.dart';
import 'package:material_ui/material_ui.dart' hide RepeatMode;
import 'package:flutter/services.dart';
import 'package:flutter/scheduler.dart';

part 'components/lazy_rows.dart';
part 'components/watch.dart';
part 'components/action.dart';
part 'components/top.dart';
part 'components/artwork.dart';
part 'components/meta.dart';
part 'components/song_row.dart';
part 'blocks/play_button.dart';
part 'blocks/data_saver.dart';
part 'blocks/moment.dart';
part 'blocks/mini.dart';
part 'blocks/player.dart';
part 'blocks/phone_player.dart';
part 'blocks/custom_colour.dart';
part 'blocks/song_details.dart';
part 'blocks/position.dart';
part 'blocks/transport.dart';
part 'blocks/volume.dart';
part 'blocks/seek_bar.dart';
part 'blocks/home.dart';
part 'blocks/taste_setup.dart';
part 'blocks/search_page.dart';
part 'blocks/search_group.dart';
part 'blocks/version_picker.dart';
part 'blocks/queue_row.dart';
part 'blocks/song_menu.dart';
part 'blocks/playlist_picker.dart';
part 'blocks/linked_playlists.dart';
part 'blocks/queue_picker.dart';
part 'blocks/notices.dart';
part 'blocks/queue_page.dart';
part 'blocks/end_control.dart';
part 'layouts/layouts_helpers.dart';
part 'layouts/luma_shell.dart';
part 'layouts/desktop.dart';
part 'layouts/desktop_preview.dart';
part 'layouts/lyrics_page.dart';
part 'blocks/blocks_helpers.dart';
part 'blocks/downloads_page.dart';
part 'blocks/sheet.dart';
part 'blocks/download_items.dart';
part 'blocks/library_page.dart';
part 'blocks/local_files.dart';
part 'blocks/playlist_pane.dart';
part 'blocks/artist_pane.dart';
part 'blocks/album_grid.dart';
part 'blocks/album_pane.dart';
part 'blocks/collection_sheet.dart';
part 'components/collection_header.dart';
part 'components/local_file_error.dart';
part 'blocks/import_page.dart';
part 'blocks/link_form.dart';
part 'blocks/review.dart';
part 'blocks/frequencies.dart';
part 'blocks/equalizer.dart';
part 'blocks/tuning.dart';
part 'blocks/listening.dart';
part 'blocks/hearing.dart';
part 'blocks/loudness.dart';
part 'blocks/future_modes.dart';
part 'blocks/sources_page.dart';
part 'blocks/settings_page.dart';
part 'blocks/app_updates.dart';
part 'blocks/crash_reports.dart';
part 'blocks/extras.dart';
part 'tokens/skin.dart';
part 'tokens/colour_profile.dart';
part 'blocks/appearance_page.dart';
part 'components/swatch.dart';
part 'tokens/luma_tokens.dart';
part 'components/draft_slider.dart';

typedef ArtBuilder = Widget Function(ArtworkHandle? handle);

enum Slot {
  dataSaver,
  moment,
  tasteSetup,
  home,
  lyrics,
  sources,
  settings,
  appUpdates,
  crashReports,
  appearance,
  desktop,
  eq,
  headphoneTuning,
  loudness,
  workout,
  downloads,
  library,
  localFiles,
  importLink,
  mini,
  player,
  search,
  queue,
}

typedef Block = Widget Function(BuildContext context, Luma luma);
int _seq = 0;
String _commandId() => '${DateTime.now().microsecondsSinceEpoch}-${_seq++}';

/// Optional UI controls whose commands have no support read in the contract.
/// Enable only when the hosting adapter implements the corresponding commands.
enum UiCapability {
  queuePoints,
  linkedPlaylists,
  dislikes,
  headphoneTuning,
  loudnessWarning,
  offlineExtras,
  wifiOnly,
  storageLimit,
  privateMode,
  mixRatio,
  crashSharing,
  lyricsOffset,
  createPlaylist,
  savePlaylist,
  removePlaylist,
  importLink,
  clearRadio,
  removeDownload,
  retryMissing,
}

final class Luma {
  Luma(
    this.api,
    this.art, {
    this.nextId = _commandId,
    this.parts = const Parts(),
    this.capabilities = const {
      UiCapability.headphoneTuning,
      UiCapability.loudnessWarning,
    },
    Map<Slot, Block> overrides = const {},
  }) : blocks = {
         Slot.lyrics: lyricsPage,
         Slot.sources: sourcesPage,
         Slot.settings: settingsPage,
         Slot.appUpdates: appUpdates,
         Slot.crashReports: crashReports,
         Slot.appearance: appearancePage,
         Slot.desktop: desktopPreview,
         Slot.eq: equalizer,
         Slot.headphoneTuning: headphoneTuning,
         Slot.loudness: loudnessSettings,
         Slot.workout: futureModes,
         Slot.downloads: downloadsPage,
         Slot.library: libraryPage,
         Slot.localFiles: localFilesPage,
         Slot.importLink: importPage,
         Slot.dataSaver: dataSaverSettings,
         Slot.moment: momentPage,
         Slot.mini: mini,
         Slot.player: player,
         Slot.home: homePage,
         Slot.tasteSetup: tasteSetup,
         Slot.search: searchPage,
         Slot.queue: queuePage,
         ...overrides,
       };
  final Set<UiCapability> capabilities;
  bool supports(UiCapability feature) => capabilities.contains(feature);
  final Parts parts;
  final AppApi api;
  final ArtBuilder art;
  final Map<Slot, Block> blocks;
  final String Function() nextId;
  String get id => nextId();
  Commands get cmd => api.commands;
  Widget block(Slot slot) => Builder(builder: (c) => blocks[slot]!(c, this));
}

class Parts {
  const Parts({
    this.artwork = _artwork,
    this.meta = _meta,
    this.playButton = _playButton,
    this.transport = _transport,
    this.volume = _volume,
    this.seekBar = _seekBar,
    this.songMenu = _showSongMenu,
    this.playlistPicker = _playlistPicker,
    this.linkedPlaylists = _linkedPlaylists,
    this.queueRow = _queueRow,
    this.searchGroup = _searchGroup,
    this.versionPicker = _versionPicker,
    this.endControl = _endControl,
  });
  final Widget Function(BuildContext, Luma, TrackView, double) artwork;
  final Widget Function(BuildContext, Luma, TrackView, bool) meta;
  final Widget Function(BuildContext, Luma, Playback, {bool compact})
  playButton;
  final Widget Function(BuildContext, Luma, Playback) transport;
  final Widget Function(BuildContext, Luma, Playback) volume;
  final Widget Function(BuildContext, Luma, Playback) seekBar;
  final Future<void> Function(BuildContext, Luma, TrackView, {Entry? entry})
  songMenu;
  final Widget Function(Luma, TrackView) playlistPicker;
  final Widget Function(BuildContext, Luma, QueueView) linkedPlaylists;
  final Widget Function(BuildContext, Luma, QueueView, int) queueRow;
  final Widget Function(BuildContext, Luma, SearchGroup) searchGroup;
  final Widget Function(BuildContext, Luma, TrackView, VersionKind)
  versionPicker;
  final Widget Function(BuildContext, Luma, QueueView) endControl;
}
