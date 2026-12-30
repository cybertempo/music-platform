/// Sizes covers are fetched in. A few fixed ones, so screens share downloads.
const _sizes = [120, listCoverPx, notificationCoverPx, 1200];

/// A song row or small tile.
const listCoverPx = 226;

/// The system's player notification and lock screen.
const notificationCoverPx = 544;

/// The size to fetch for a cover drawn [screenPx] real pixels wide.
int coverPx(double screenPx, {required bool savingData}) {
  if (!screenPx.isFinite) return savingData ? notificationCoverPx : _sizes.last;
  // Up to a tenth of stretching can't be seen.
  final needed = screenPx * 0.9 / (savingData ? 2 : 1);
  return _sizes.firstWhere((s) => s >= needed, orElse: () => _sizes.last);
}

final _size = RegExp(r'=(?:w(\d+)-h(\d+)|s(\d+))(?=-|$)');

/// [url] with its longer side at [px]. The engine sends covers at full size in the form
/// Google's image servers use (`…=w1200-h1200-l90-rj`); any other URL has only one size
/// and comes back unchanged.
String resizedCover(String url, int px) {
  final host = Uri.tryParse(url)?.host ?? '';
  if (!host.endsWith('.googleusercontent.com') &&
      !host.endsWith('.ggpht.com')) {
    return url;
  }
  return url.replaceFirstMapped(_size, (m) {
    if (m[3] != null) return '=s$px';
    final w = int.parse(m[1]!), h = int.parse(m[2]!);
    final longest = w > h ? w : h;
    return longest == 0
        ? m[0]!
        : '=w${(w * px / longest).round()}-h${(h * px / longest).round()}';
  });
}
