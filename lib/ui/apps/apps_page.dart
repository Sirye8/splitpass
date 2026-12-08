import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';

import '../../core/targets.dart';
import '../app_model.dart';
import '../motion.dart';
import '../strings.dart';

/// Opens the system file picker for a program. Returns its path, or null.
typedef PickExe = Future<String?> Function();

Future<String?> _pickExe() async {
  final result = await FilePicker.pickFiles(
    dialogTitle: S.pickAppTitle,
    type: FileType.custom,
    allowedExtensions: const ['exe'],
  );
  return result?.files.single.path;
}

class AppsPage extends StatefulWidget {
  const AppsPage({super.key, required this.model, PickExe? pickExe})
    : pickExe = pickExe ?? _pickExe;

  final AppModel model;
  final PickExe pickExe;

  @override
  State<AppsPage> createState() => _AppsPageState();
}

class _AppsPageState extends State<AppsPage> {
  final _listKey = GlobalKey<AnimatedListState>();
  final _site = TextEditingController();
  late List<Target> _shown = [...widget.model.settings.customTargets];
  String? _siteError;
  String? _appError;

  @override
  void initState() {
    super.initState();
    widget.model.addListener(_syncList);
  }

  @override
  void dispose() {
    widget.model.removeListener(_syncList);
    _site.dispose();
    super.dispose();
  }

  /// Animates entries in and out as the model's custom list changes.
  void _syncList() {
    final next = widget.model.settings.customTargets;
    final list = _listKey.currentState;
    final duration = Motion.of(context, Motion.quick);
    for (var i = _shown.length - 1; i >= 0; i--) {
      final gone = _shown[i];
      if (!next.any((t) => t.id == gone.id)) {
        _shown.removeAt(i);
        list?.removeItem(
          i,
          (context, animation) => _entry(gone, animation),
          duration: duration,
        );
      }
    }
    for (var i = 0; i < next.length; i++) {
      if (!_shown.any((t) => t.id == next[i].id)) {
        _shown.insert(i, next[i]);
        list?.insertItem(i, duration: duration);
      }
    }
    _shown = [...next];
    setState(() {});
  }

  Future<void> _addApp() async {
    final path = await widget.pickExe();
    if (path == null || !mounted) return;
    setState(() => _appError = widget.model.addApp(path));
  }

  void _addSite() {
    final error = widget.model.addWebsite(_site.text);
    setState(() => _siteError = error);
    if (error == null) _site.clear();
  }

  @override
  Widget build(BuildContext context) {
    final model = widget.model;
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;

    return ListView(
      padding: const EdgeInsets.fromLTRB(0, 8, 0, 16),
      children: [
        if (model.busy)
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
            child: Row(
              children: [
                Icon(
                  Icons.info_outline_rounded,
                  size: 18,
                  color: scheme.primary,
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    S.changeWhileOn,
                    style: text.bodySmall?.copyWith(
                      color: scheme.onSurfaceVariant,
                    ),
                  ),
                ),
              ],
            ),
          ),
        _Header(title: S.presets, help: S.presetsHelp),
        for (final preset in model.presets)
          SwitchListTile(
            value: model.isPresetOn(preset),
            onChanged: (on) => model.setPreset(preset, on),
            title: Text(preset.name),
            subtitle: Text(
              S.presetDetail(preset.processes.length, preset.domains.length),
            ),
            secondary: _Monogram(name: preset.name),
          ),
        const SizedBox(height: 16),
        const _Header(title: S.yourApps),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              OutlinedButton.icon(
                onPressed: _addApp,
                icon: const Icon(Icons.add_rounded),
                label: const Text(S.addApp),
              ),
              if (_appError != null)
                Padding(
                  padding: const EdgeInsets.only(top: 4, left: 4),
                  child: Text(
                    _appError!,
                    style: text.bodySmall?.copyWith(color: scheme.error),
                  ),
                ),
              const SizedBox(height: 12),
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Expanded(
                    child: TextField(
                      controller: _site,
                      onSubmitted: (_) => _addSite(),
                      onChanged: (_) {
                        if (_siteError != null) {
                          setState(() => _siteError = null);
                        }
                      },
                      keyboardType: TextInputType.url,
                      autocorrect: false,
                      decoration: InputDecoration(
                        labelText: S.siteLabel,
                        hintText: S.siteHint,
                        errorText: _siteError,
                        errorMaxLines: 2,
                        border: const OutlineInputBorder(),
                        isDense: true,
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  // Matches the dense field's 48px height.
                  FilledButton.tonal(
                    onPressed: _addSite,
                    style: FilledButton.styleFrom(
                      minimumSize: const Size(0, 48),
                    ),
                    child: const Text(S.addSite),
                  ),
                ],
              ),
            ],
          ),
        ),
        const SizedBox(height: 8),
        if (_shown.isEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
            child: Text(
              S.yourAppsEmpty,
              style: text.bodyMedium?.copyWith(color: scheme.onSurfaceVariant),
            ),
          ),
        AnimatedList(
          key: _listKey,
          shrinkWrap: true,
          physics: const NeverScrollableScrollPhysics(),
          initialItemCount: _shown.length,
          itemBuilder: (context, index, animation) =>
              _entry(_shown[index], animation),
        ),
      ],
    );
  }

  Widget _entry(Target target, Animation<double> animation) {
    final isApp = target.processes.isNotEmpty;
    return SizeTransition(
      sizeFactor: CurvedAnimation(parent: animation, curve: Motion.curve),
      child: FadeTransition(
        opacity: animation,
        child: ListTile(
          leading: Icon(
            isApp ? Icons.sports_esports_rounded : Icons.language_rounded,
          ),
          title: Text(
            target.name,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
          subtitle: Text(
            isApp ? target.processes.join(', ') : S.siteLabel,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
          trailing: IconButton(
            tooltip: S.remove(target.name),
            icon: const Icon(Icons.close_rounded),
            onPressed: () => widget.model.removeCustom(target),
          ),
        ),
      ),
    );
  }
}

class _Header extends StatelessWidget {
  const _Header({required this.title, this.help});

  final String title;
  final String? help;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 12, 16, 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            header: true,
            child: Text(
              title,
              style: text.titleSmall?.copyWith(
                color: scheme.primary,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          if (help != null) ...[
            const SizedBox(height: 2),
            Text(
              help!,
              style: text.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
            ),
          ],
        ],
      ),
    );
  }
}

/// The first letter of a preset, standing in for its logo, which we don't
/// ship.
class _Monogram extends StatelessWidget {
  const _Monogram({required this.name});

  final String name;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return ExcludeSemantics(
      child: CircleAvatar(
        radius: 18,
        backgroundColor: scheme.secondaryContainer,
        foregroundColor: scheme.onSecondaryContainer,
        child: Text(
          name.isEmpty ? '?' : name[0].toUpperCase(),
          style: const TextStyle(fontWeight: FontWeight.w700),
        ),
      ),
    );
  }
}
