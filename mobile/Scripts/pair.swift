#!/usr/bin/env swift
import AppKit
import CoreImage
import CryptoKit
import Foundation

// Print a public connection card. The QR carries no password or private key.

let arguments = Array(CommandLine.arguments.dropFirst())
guard arguments.count >= 2, arguments.count <= 5 else {
    FileHandle.standardError.write(Data("Usage: pair.swift HOST OUTPUT_DIR [NAME [PORT [USER]]]\n".utf8))
    exit(2)
}
let port = arguments.count >= 4 ? Int(arguments[3]) ?? 0 : 22
guard 1...65535 ~= port else { throw CocoaError(.validationMissingMandatoryProperty) }
let directory = URL(fileURLWithPath: arguments[1], isDirectory: true)
let keys = try ["ed25519", "ecdsa"].compactMap { name -> String? in
    let file = URL(fileURLWithPath: "/etc/ssh/ssh_host_\(name)_key.pub")
    guard FileManager.default.fileExists(atPath: file.path) else { return nil }
    let parts = try String(contentsOf: file, encoding: .utf8).split(separator: " ")
    guard parts.count > 1, let raw = Data(base64Encoded: String(parts[1])) else { return nil }
    return "SHA256:" + Data(SHA256.hash(data: raw)).base64EncodedString().replacingOccurrences(of: "=", with: "")
}
guard !keys.isEmpty else {
    FileHandle.standardError.write(Data("No SSH host keys. Verify Remote Login on this computer.\n".utf8))
    exit(1)
}
let object: [String: Any] = [
    "version": 1,
    "alternate": ProcessInfo.processInfo.environment["MOONSHIP_ALTERNATE"] ?? "",
    "name": arguments.count >= 3 ? arguments[2] : Host.current().localizedName ?? arguments[0],
    "endpoint": [
        "user": arguments.count >= 5 ? arguments[4] : NSUserName(),
        "host": arguments[0], "port": port, "fingerprints": keys,
    ],
]
let card = try JSONSerialization.data(withJSONObject: object, options: [.sortedKeys, .withoutEscapingSlashes])
try FileManager.default.createDirectory(
    at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
try card.write(to: directory.appendingPathComponent("MoonshipConnection.json"), options: .atomic)
let generator = CIFilter(name: "CIQRCodeGenerator", parameters: ["inputMessage": card, "inputCorrectionLevel": "M"])
guard let code = generator?.outputImage else { throw CocoaError(.coderInvalidValue) }
let border = code.extent.insetBy(dx: -4, dy: -4)
let image = code.composited(over: CIImage(color: .white).cropped(to: border))
    .transformed(by: CGAffineTransform(scaleX: 10, y: 10))
try CIContext().writePNGRepresentation(
    of: image, to: directory.appendingPathComponent("MoonshipPair.png"),
    format: .RGBA8, colorSpace: CGColorSpaceCreateDeviceRGB())
print("Wrote MoonshipConnection.json and MoonshipPair.png to \(directory.path)")
