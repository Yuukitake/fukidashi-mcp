import Flutter
import UIKit

@main
@objc class AppDelegate: FlutterAppDelegate, FlutterImplicitEngineDelegate, UIDocumentPickerDelegate {
  private var pending: (URL, FlutterResult)?
  private var files: FlutterMethodChannel?

  func didInitializeImplicitFlutterEngine(_ engineBridge: FlutterImplicitEngineBridge) {
    GeneratedPluginRegistrant.register(with: engineBridge.pluginRegistry)
    guard let registrar = engineBridge.pluginRegistry.registrar(forPlugin: "FukidashiFiles") else { return }
    let channel = FlutterMethodChannel(name: "dev.yuukitake.fukidashi/files",
                                       binaryMessenger: registrar.messenger())
    files = channel
    channel.setMethodCallHandler { [weak self] call, result in
      guard let self else { return result(FlutterMethodNotImplemented) }
      switch call.method {
      case "ortPath":
        result(Bundle.main.privateFrameworksURL?.appendingPathComponent("onnxruntime.framework/onnxruntime").path)
      case "importFolder":
        guard self.pending == nil, let args = call.arguments as? [String: Any],
              let path = args["parent"] as? String,
              let root = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first,
              let host = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene })
                .flatMap({ $0.windows }).first(where: { $0.isKeyWindow })?.rootViewController else {
          return result(FlutterError(code: "folder", message: "Cannot open folder picker", details: nil))
        }
        let parent = URL(fileURLWithPath: path).resolvingSymlinksInPath()
        guard parent.lastPathComponent.hasPrefix("import-"),
          parent.deletingLastPathComponent().path == root.appendingPathComponent("temp").resolvingSymlinksInPath().path else {
          return result(FlutterError(code: "folder", message: "Invalid import destination", details: nil))
        }
        self.pending = (parent, result)
        let picker = UIDocumentPickerViewController(documentTypes: ["public.folder"], in: .open)
        picker.delegate = self
        host.present(picker, animated: true)
      default: result(FlutterMethodNotImplemented)
      }
    }
  }

  func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
    pending?.1(nil)
    pending = nil
  }

  func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
    guard let (parent, reply) = pending else { return }
    pending = nil
    guard let folder = urls.first else { return reply(nil) }
    DispatchQueue.global(qos: .userInitiated).async {
      let scoped = folder.startAccessingSecurityScopedResource()
      defer { if scoped { folder.stopAccessingSecurityScopedResource() } }
      do {
        let fm = FileManager.default
        let name = folder.lastPathComponent
        let out = parent.appendingPathComponent(["", ".", "..", "/"].contains(name) ? "Chapter" : name)
        try fm.createDirectory(at: out, withIntermediateDirectories: false)
        let pages = try fm.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.isRegularFileKey, .isSymbolicLinkKey], options: [.skipsHiddenFiles])
        for page in pages where ["jpg", "jpeg", "webp", "png"].contains(page.pathExtension.lowercased()) {
          let meta = try page.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
          if meta.isRegularFile == true && meta.isSymbolicLink != true {
            try fm.copyItem(at: page, to: out.appendingPathComponent(page.lastPathComponent))
          }
        }
        DispatchQueue.main.async { reply(out.path) }
      } catch {
        DispatchQueue.main.async { reply(FlutterError(code: "folder", message: error.localizedDescription, details: nil)) }
      }
    }
  }
}
