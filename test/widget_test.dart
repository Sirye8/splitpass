import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:splitpass/main.dart';

void main() {
  testWidgets('app starts on the home screen with Material 3', (tester) async {
    await tester.pumpWidget(const SplitPassApp());

    expect(find.text('SplitPass'), findsOneWidget);
    final app = tester.widget<MaterialApp>(find.byType(MaterialApp));
    expect(app.theme!.useMaterial3, isTrue);
  });
}
