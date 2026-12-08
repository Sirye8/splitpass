import 'package:flutter/material.dart';

/// Motion rules for the whole app: Material's emphasized easing, short
/// durations, and nothing at all when Windows "Show animations" is off.
abstract final class Motion {
  /// State changes that the eye should follow: the Connect disc, the lane.
  static const state = Durations.long1; // 450 ms

  /// Small swaps: labels, icons, chips.
  static const quick = Durations.medium2; // 300 ms

  /// Exits: shorter and quieter than the matching entrance.
  static const exitQuick = Durations.short3; // 150 ms

  static const curve = Curves.easeInOutCubicEmphasized;
  static const enter = Easing.emphasizedDecelerate;
  static const exit = Easing.emphasizedAccelerate;

  static bool off(BuildContext context) =>
      MediaQuery.maybeDisableAnimationsOf(context) ?? false;

  /// [duration], or zero when animations are off.
  static Duration of(BuildContext context, Duration duration) =>
      off(context) ? Duration.zero : duration;
}
