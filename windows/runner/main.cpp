#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <windows.h>

#include "flutter_window.h"
#include "utils.h"

namespace {

// Puts this process in a Job Object that kills every member when its last
// handle closes. Child processes (the engines) inherit the job, so they die
// with the app even if it crashes or is killed from Task Manager. The handle
// is deliberately never closed: Windows closes it when the process exits.
void JoinKillOnCloseJob() {
  HANDLE job = ::CreateJobObjectW(nullptr, nullptr);
  if (job == nullptr) {
    return;
  }
  JOBOBJECT_EXTENDED_LIMIT_INFORMATION info = {};
  info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
  if (!::SetInformationJobObject(job, JobObjectExtendedLimitInformation,
                                 &info, sizeof(info)) ||
      !::AssignProcessToJobObject(job, ::GetCurrentProcess())) {
    // Without the job the app still works; engines just aren't guaranteed
    // to stop if the app is killed. The Dart side cleans up on a normal exit.
    ::CloseHandle(job);
  }
}

// Two copies would fight over the same engines and the same adapter. If one
// is already running (maybe hidden in the tray), bring its window forward and
// let this copy exit. The mutex lives as long as the process.
bool AlreadyRunning() {
  ::CreateMutexW(nullptr, FALSE, L"Local\\SplitPass.SingleInstance");
  if (::GetLastError() != ERROR_ALREADY_EXISTS) {
    return false;
  }
  HWND other = ::FindWindowW(L"FLUTTER_RUNNER_WIN32_WINDOW", L"SplitPass");
  if (other != nullptr) {
    ::ShowWindow(other, ::IsIconic(other) ? SW_RESTORE : SW_SHOW);
    ::SetForegroundWindow(other);
  }
  return true;
}

}  // namespace

int APIENTRY wWinMain(_In_ HINSTANCE instance, _In_opt_ HINSTANCE prev,
                      _In_ wchar_t *command_line, _In_ int show_command) {
  if (AlreadyRunning()) {
    return EXIT_SUCCESS;
  }
  JoinKillOnCloseJob();

  // Attach to console when present (e.g., 'flutter run') or create a
  // new console when running with a debugger.
  if (!::AttachConsole(ATTACH_PARENT_PROCESS) && ::IsDebuggerPresent()) {
    CreateAndAttachConsole();
  }

  // Initialize COM, so that it is available for use in the library and/or
  // plugins.
  ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);

  flutter::DartProject project(L"data");

  std::vector<std::string> command_line_arguments =
      GetCommandLineArguments();

  project.set_dart_entrypoint_arguments(std::move(command_line_arguments));

  FlutterWindow window(project);
  Win32Window::Point origin(10, 10);
  Win32Window::Size size(420, 640);
  if (!window.Create(L"SplitPass", origin, size)) {
    return EXIT_FAILURE;
  }
  window.SetQuitOnClose(true);

  ::MSG msg;
  while (::GetMessage(&msg, nullptr, 0, 0)) {
    ::TranslateMessage(&msg);
    ::DispatchMessage(&msg);
  }

  ::CoUninitialize();
  return EXIT_SUCCESS;
}
