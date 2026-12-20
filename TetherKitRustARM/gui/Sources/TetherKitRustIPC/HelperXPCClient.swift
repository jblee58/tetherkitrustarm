import CTetherCore
import Foundation

public enum HelperXPCError: LocalizedError, Sendable {
    case timeoutOrUnreachable(String)
    case malformedReply(String)
    case daemonError(String)

    public var errorDescription: String? {
        switch self {
        case .timeoutOrUnreachable(let msg): return msg
        case .malformedReply(let msg): return "Invalid XPC reply: \(msg)"
        case .daemonError(let msg): return msg
        }
    }
}

public enum HelperXPCClient {
    private final class CallbackBox: @unchecked Sendable {
        let continuation: CheckedContinuation<String, Error>
        init(_ continuation: CheckedContinuation<String, Error>) {
            self.continuation = continuation
        }
    }

    public static func call(
        payloadObject: [String: Any],
        timeoutMs: UInt32 = HelperConstants.xpcTimeoutMs
    ) async throws -> String {
        let payloadData = try JSONSerialization.data(withJSONObject: payloadObject)
        let payloadString = String(data: payloadData, encoding: .utf8) ?? "{}"

        return try await withCheckedThrowingContinuation { continuation in
            let box = Unmanaged.passRetained(CallbackBox(continuation))
            HelperConstants.machServiceName.withCString { servicePtr in
                payloadString.withCString { payloadPtr in
                    tether_xpc_call_async(
                        servicePtr,
                        payloadPtr,
                        timeoutMs,
                        box.toOpaque()
                    ) { context, replyPtr, errPtr in
                        guard let context else { return }
                        let retained = Unmanaged<CallbackBox>.fromOpaque(context).takeRetainedValue()
                        if let errPtr {
                            let errStr = String(cString: errPtr)
                            retained.continuation.resume(throwing: HelperXPCError.timeoutOrUnreachable(errStr))
                        } else if let replyPtr {
                            retained.continuation.resume(returning: String(cString: replyPtr))
                        } else {
                            retained.continuation.resume(throwing: HelperXPCError.malformedReply("empty reply"))
                        }
                    }
                }
            }
        }
    }

    private static func decodeEnvelope<T: Decodable & Sendable>(_ type: T.Type, raw: String) throws -> T {
        guard let data = raw.data(using: .utf8) else {
            throw HelperXPCError.malformedReply("Invalid UTF-8")
        }
        let envelope = try JSONDecoder().decode(RpcEnvelope<T>.self, from: data)
        if !envelope.ok {
            throw HelperXPCError.daemonError(envelope.error ?? "unknown daemon error")
        }
        guard let payload = envelope.data else {
            throw HelperXPCError.malformedReply("missing data field")
        }
        return payload
    }

    public static func probeVersion(timeoutMs: UInt32 = HelperConstants.xpcTimeoutMs) async throws -> HelperVersionPayload {
        let raw = try await call(payloadObject: ["cmd": "version"], timeoutMs: timeoutMs)
        return try decodeEnvelope(HelperVersionPayload.self, raw: raw)
    }

    public static func sessionsStatus() async throws -> [SessionSnapshot] {
        let raw = try await call(payloadObject: ["cmd": "sessions_status"], timeoutMs: HelperConstants.xpcTimeoutMs)
        return try decodeEnvelope([SessionSnapshot].self, raw: raw)
    }

    public static func startSession(stableId: String, mtu: UInt32 = 1500, setDefaultRoute: Bool = true) async throws -> SessionSnapshot {
        let raw = try await call(
            payloadObject: [
                "cmd": "start_session",
                "stable_id": stableId,
                "mtu": mtu,
                "set_default_route": setDefaultRoute,
            ],
            timeoutMs: HelperConstants.sessionXpcTimeoutMs
        )
        return try decodeEnvelope(SessionSnapshot.self, raw: raw)
    }

    public static func stopSession(stableId: String) async throws -> Bool {
        let raw = try await call(
            payloadObject: ["cmd": "stop_session", "stable_id": stableId],
            timeoutMs: HelperConstants.xpcTimeoutMs
        )
        return try decodeEnvelope(Bool.self, raw: raw)
    }

    public static func stopAllSessions() async throws -> Int {
        let raw = try await call(
            payloadObject: ["cmd": "stop_all"],
            timeoutMs: HelperConstants.xpcTimeoutMs
        )
        return try decodeEnvelope(Int.self, raw: raw)
    }
}
