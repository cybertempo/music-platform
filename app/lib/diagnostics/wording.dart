/// What a problem is called. Says what was seen, and never names a cause that isn't
/// known: a stream that stops can be the signal, the provider or the app.
library;

typedef Wording = ({String title, String detail});

/// A song that broke, by the cause's name in the engine (`cause.rs`). [error] is the
/// kind of error behind it. [source] is what the provider is called, [local] a file on
/// this device.
Wording songProblem(
  String code, {
  required String error,
  required String source,
  required bool local,
}) => switch (code) {
  'no_internet' => (
    title: 'No internet connection',
    detail: 'This device had no network. Songs saved on it still play.',
  ),
  'network' => (
    title: 'Connection interrupted',
    detail: 'The song stopped arriving from $source.',
  ),
  'refused' => (
    title: 'Song link refused',
    detail: '$source refused the link to this song.',
  ),
  'rate_limited' => (
    title: '$source asked for a pause',
    detail: 'It got too many requests from this network for now.',
  ),
  'blocked' => (
    title: '$source is blocking this network',
    detail:
        'It wants proof that you\'re not a bot. Mobile data or another Wi-Fi '
        'may work. Songs on this device still play.',
  ),
  'unreadable' => (
    title: 'This song can\'t be read',
    detail: 'The player couldn\'t make sense of the audio.',
  ),
  'gone' => switch (error) {
    _ when local => (
      title: 'File not found',
      detail:
          'The song\'s file wasn\'t where it was before. It may have been '
          'moved, renamed or deleted.',
    ),
    'extractor_outdated' => (
      title: '$source can\'t be read right now',
      detail: 'The app didn\'t understand its answer. An update may be needed.',
    ),
    'auth_required' => (
      title: 'Sign-in needed',
      detail: '$source only plays this song for people who are signed in.',
    ),
    _ => (
      title: 'Song unavailable',
      detail:
          '$source didn\'t offer this song. It may have been removed or '
          'limited to other countries.',
    ),
  },
  'internal' => (
    title: 'Problem inside the app',
    detail: 'The app couldn\'t load this song.',
  ),
  _ => (
    title: 'Playback stopped',
    detail: 'The player stopped without saying why.',
  ),
};

/// Causes that pressing Retry can't change.
bool worthRetrying(String code) => !const {'gone', 'unreadable'}.contains(code);

/// The parts of the app, by the name they report under.
String partName(String component) => switch (component) {
  'cache' => 'Stored songs',
  'engine' || 'core' => 'Playback engine',
  'enricher' || 'info' => 'Lyrics and song details',
  'library' => 'Library',
  'recommend' || 'taste' => 'Recommendations',
  'source local' || 'local' || 'folders' => 'Local files',
  'source ytmusic' => 'YouTube Music',
  'resolver host' || 'resolver ytdlp' || 'ytdlp' || 'plugins' => 'Song lookup',
  'tuning' => 'Headphone tuning',
  '' => 'App',
  final c => '${c[0].toUpperCase()}${c.substring(1)}',
};
