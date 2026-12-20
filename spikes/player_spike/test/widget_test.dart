import 'package:flutter_test/flutter_test.dart';
import 'package:player_spike/main.dart';

void main() {
  test('EQ chain has one labelled filter per band', () {
    final chain = eqChain(List.filled(bands.length, 0));
    expect(chain.split(',').length, bands.length);
    expect(chain, startsWith('@eq0:lavfi=[equalizer=f=31:'));
  });
}
