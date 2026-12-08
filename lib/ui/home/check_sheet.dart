import 'package:flutter/material.dart';

import '../../engines/diagnostics.dart';
import '../app_model.dart';
import '../motion.dart';
import '../strings.dart';

/// Opens the Check sheet: runs the checks and lists each result as one plain
/// line, with Check again at the bottom.
void showCheckSheet(BuildContext context, AppModel model) {
  showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    showDragHandle: true,
    builder: (context) => SizedBox(
      height: MediaQuery.sizeOf(context).height * 0.75,
      child: CheckSheet(model: model),
    ),
  );
}

class CheckSheet extends StatefulWidget {
  const CheckSheet({super.key, required this.model});

  final AppModel model;

  @override
  State<CheckSheet> createState() => _CheckSheetState();
}

class _CheckSheetState extends State<CheckSheet> {
  late Future<List<CheckResult>> _results = widget.model.runChecks();

  void _again() => setState(() => _results = widget.model.runChecks());

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final scheme = Theme.of(context).colorScheme;
    return FutureBuilder<List<CheckResult>>(
      future: _results,
      builder: (context, snapshot) {
        final done = snapshot.connectionState == ConnectionState.done;
        final results = snapshot.data ?? const <CheckResult>[];
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 0, 20, 8),
              child: Semantics(
                header: true,
                child: Text(S.checkTitle, style: text.titleMedium),
              ),
            ),
            Expanded(
              child: AnimatedSwitcher(
                duration: Motion.of(context, Motion.quick),
                child: !done
                    ? Center(
                        key: const ValueKey('checking'),
                        child: Semantics(
                          liveRegion: true,
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              const CircularProgressIndicator(),
                              const SizedBox(height: 16),
                              Text(S.checking,
                                  style: text.bodyMedium?.copyWith(
                                      color: scheme.onSurfaceVariant)),
                            ],
                          ),
                        ),
                      )
                    : ListView(
                        key: const ValueKey('results'),
                        padding: const EdgeInsets.only(bottom: 8),
                        children: [for (final r in results) _ResultTile(r)],
                      ),
              ),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
              child: FilledButton.tonal(
                onPressed: done ? _again : null,
                style: FilledButton.styleFrom(minimumSize: const Size(0, 48)),
                child: const Text(S.checkAgain),
              ),
            ),
          ],
        );
      },
    );
  }
}

class _ResultTile extends StatelessWidget {
  const _ResultTile(this.result);

  final CheckResult result;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final (icon, color, word) = switch (result.status) {
      CheckStatus.ok => (Icons.check_circle_rounded, scheme.primary, S.checkOk),
      CheckStatus.warn => (Icons.info_rounded, scheme.tertiary, S.checkWarn),
      CheckStatus.fail => (Icons.error_rounded, scheme.error, S.checkFail),
    };
    return MergeSemantics(
      child: ListTile(
        leading: Icon(icon, color: color, semanticLabel: word),
        title: Text(result.title),
        subtitle: Text(result.detail),
      ),
    );
  }
}
