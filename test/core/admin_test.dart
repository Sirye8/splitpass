import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/core/admin.dart';

void main() {
  test('isElevated answers without throwing, and is false off Windows', () {
    final elevated = isElevated();
    if (!Platform.isWindows) expect(elevated, isFalse);
  });
}
