import UniformTypeIdentifiers
import WebKit

/// Serves the bundled `web` folder at `cricket://app/`. Pages opened from
/// `file://` can't load modules or `fetch`.
final class BundleScheme: NSObject, WKURLSchemeHandler {
    static let name = "cricket"
    static let home = URL(string: "cricket://app/index.html")!

    private let root = Bundle.main.resourceURL!.appending(path: "web").standardizedFileURL

    func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
        guard let url = task.request.url, let file = file(for: url), let data = try? Data(contentsOf: file) else {
            task.didFailWithError(URLError(.fileDoesNotExist))
            return
        }
        let response = HTTPURLResponse(
            url: url, statusCode: 200, httpVersion: "HTTP/1.1",
            headerFields: ["Content-Type": mime(file), "Content-Length": "\(data.count)"])!
        task.didReceive(response)
        task.didReceive(data)
        task.didFinish()
    }

    func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {}

    private func file(for url: URL) -> URL? {
        let file = root.appending(path: url.path(percentEncoded: false)).standardizedFileURL
        return file.path.hasPrefix(root.path + "/") ? file : nil
    }

    /// Modules and streamed wasm are refused under any other type.
    private func mime(_ file: URL) -> String {
        switch file.pathExtension {
        case "js", "mjs": "text/javascript"
        case "wasm": "application/wasm"
        case let ext: UTType(filenameExtension: ext)?.preferredMIMEType ?? "application/octet-stream"
        }
    }
}
