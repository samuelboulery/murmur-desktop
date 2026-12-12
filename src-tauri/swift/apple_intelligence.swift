import AVFoundation
import Dispatch
import Foundation
import FoundationModels
import Speech

@available(macOS 26.0, *)
@Generable
private struct CleanedTranscript: Sendable {
    let cleanedText: String
}

// MARK: - Swift implementation for Apple LLM integration
// This file is compiled via Cargo build script for Apple Silicon targets

private typealias ResponsePointer = UnsafeMutablePointer<AppleLLMResponse>

private func duplicateCString(_ text: String) -> UnsafeMutablePointer<CChar>? {
    return text.withCString { basePointer in
        guard let duplicated = strdup(basePointer) else {
            return nil
        }
        return duplicated
    }
}

private func truncatedText(_ text: String, limit: Int) -> String {
    guard limit > 0 else { return text }
    let words = text.split(
        maxSplits: .max,
        omittingEmptySubsequences: true,
        whereSeparator: { $0.isWhitespace || $0.isNewline }
    )
    if words.count <= limit {
        return text
    }
    return words.prefix(limit).joined(separator: " ")
}

@_cdecl("is_apple_intelligence_available")
public func isAppleIntelligenceAvailable() -> Int32 {
    guard #available(macOS 26.0, *) else {
        return 0
    }

    let model = SystemLanguageModel.default
    switch model.availability {
    case .available:
        return 1
    case .unavailable:
        return 0
    }
}

@_cdecl("process_text_with_system_prompt_apple")
public func processTextWithSystemPrompt(
    _ systemPrompt: UnsafePointer<CChar>,
    _ userContent: UnsafePointer<CChar>,
    maxTokens: Int32
) -> UnsafeMutablePointer<AppleLLMResponse> {
    let swiftSystemPrompt = String(cString: systemPrompt)
    let swiftUserContent = String(cString: userContent)
    let responsePtr = ResponsePointer.allocate(capacity: 1)
    responsePtr.initialize(to: AppleLLMResponse(response: nil, success: 0, error_message: nil))

    guard #available(macOS 26.0, *) else {
        responsePtr.pointee.error_message = duplicateCString(
            "Apple Intelligence requires macOS 26 or newer."
        )
        return responsePtr
    }

    let model = SystemLanguageModel.default
    guard model.availability == .available else {
        responsePtr.pointee.error_message = duplicateCString(
            "Apple Intelligence is not currently available on this device."
        )
        return responsePtr
    }

    let tokenLimit = max(0, Int(maxTokens))
    let semaphore = DispatchSemaphore(value: 0)

    // Thread-safe container to pass results from async task back to calling thread
    final class ResultBox: @unchecked Sendable {
        var response: String?
        var error: String?
    }
    let box = ResultBox()

    Task.detached(priority: .userInitiated) {
        defer { semaphore.signal() }
        do {
            let session = LanguageModelSession(
                model: model,
                instructions: swiftSystemPrompt
            )
            var output: String

            do {
                let structured = try await session.respond(
                    to: swiftUserContent,
                    generating: CleanedTranscript.self
                )
                output = structured.content.cleanedText
            } catch {
                let fallbackGeneration = try await session.respond(to: swiftUserContent)
                output = fallbackGeneration.content
            }

            if tokenLimit > 0 {
                output = truncatedText(output, limit: tokenLimit)
            }
            box.response = output
        } catch {
            box.error = error.localizedDescription
        }
    }

    semaphore.wait()

    // Write to responsePtr on the calling thread after task completes
    if let response = box.response {
        responsePtr.pointee.response = duplicateCString(response)
        responsePtr.pointee.success = 1
    } else {
        responsePtr.pointee.error_message = duplicateCString(box.error ?? "Unknown error")
    }

    return responsePtr
}

@_cdecl("free_apple_llm_response")
public func freeAppleLLMResponse(_ response: UnsafeMutablePointer<AppleLLMResponse>?) {
    guard let response = response else { return }

    if let responseStr = response.pointee.response {
        free(UnsafeMutablePointer(mutating: responseStr))
    }

    if let errorStr = response.pointee.error_message {
        free(UnsafeMutablePointer(mutating: errorStr))
    }

    response.deallocate()
}
// MARK: - klythi: Apple Intelligence for the modes, reports, titles, questions

/// Why the model of Apple Intelligence can or cannot answer, as the Mac
/// shows it: 0 available, 1 macOS older than 26, 2 a Mac that cannot run
/// it, 3 Apple Intelligence turned off, 4 the model still downloading,
/// 5 another reason.
@_cdecl("apple_intelligence_status")
public func appleIntelligenceStatus() -> Int32 {
    guard #available(macOS 26.0, *) else {
        return 1
    }
    switch SystemLanguageModel.default.availability {
    case .available:
        return 0
    case .unavailable(let reason):
        switch reason {
        case .deviceNotEligible:
            return 2
        case .appleIntelligenceNotEnabled:
            return 3
        case .modelNotReady:
            return 4
        @unknown default:
            return 5
        }
    }
}

/// One answer of the model of Apple Intelligence to `text`, following
/// `instructions`, at the temperature of the Mac's engines (0.3).
@_cdecl("apple_text_respond")
public func appleTextRespond(
    _ instructions: UnsafePointer<CChar>,
    _ text: UnsafePointer<CChar>
) -> UnsafeMutablePointer<AppleLLMResponse> {
    let swiftInstructions = String(cString: instructions)
    let swiftText = String(cString: text)
    let responsePtr = ResponsePointer.allocate(capacity: 1)
    responsePtr.initialize(to: AppleLLMResponse(response: nil, success: 0, error_message: nil))

    guard #available(macOS 26.0, *) else {
        responsePtr.pointee.error_message = duplicateCString("unavailable")
        return responsePtr
    }
    guard SystemLanguageModel.default.availability == .available else {
        responsePtr.pointee.error_message = duplicateCString("unavailable")
        return responsePtr
    }

    let box = BridgeResult()
    let semaphore = DispatchSemaphore(value: 0)
    Task.detached(priority: .userInitiated) {
        defer { semaphore.signal() }
        do {
            let session = LanguageModelSession(
                model: SystemLanguageModel.default,
                instructions: swiftInstructions
            )
            let answer = try await session.respond(
                to: swiftText,
                options: GenerationOptions(temperature: 0.3)
            )
            box.text = answer.content
        } catch {
            box.error = error.localizedDescription
        }
    }
    semaphore.wait()
    box.write(to: responsePtr)
    return responsePtr
}

/// What a task hands back to the thread that waits on it.
private final class BridgeResult: @unchecked Sendable {
    var text: String?
    var error: String?

    func write(to responsePtr: UnsafeMutablePointer<AppleLLMResponse>) {
        if let text = text {
            responsePtr.pointee.response = duplicateCString(text)
            responsePtr.pointee.success = 1
        } else {
            responsePtr.pointee.error_message = duplicateCString(error ?? "Unknown error")
        }
    }
}

// MARK: - klythi: speech recognition of macOS, on the device only

/// Which recognizer of macOS can transcribe here: 2 SpeechAnalyzer
/// (macOS 26), 1 SFSpeechRecognizer on the device (older macOS, for the
/// languages it has on the device), 0 none.
@_cdecl("apple_speech_engine")
public func appleSpeechEngine() -> Int32 {
    if #available(macOS 26.0, *) {
        return 2
    }
    if let recognizer = SFSpeechRecognizer(), recognizer.supportsOnDeviceRecognition {
        return 1
    }
    return 0
}

/// The speech recognition permission, which only SFSpeechRecognizer needs:
/// 0 not asked yet, 1 denied, 2 restricted, 3 granted.
@_cdecl("apple_speech_authorization")
public func appleSpeechAuthorization() -> Int32 {
    return authorizationCode(SFSpeechRecognizer.authorizationStatus())
}

/// Asks for the speech recognition permission if it was never asked, and
/// waits for the answer. Codes of `apple_speech_authorization`.
@_cdecl("apple_speech_request_authorization")
public func appleSpeechRequestAuthorization() -> Int32 {
    let current = SFSpeechRecognizer.authorizationStatus()
    guard current == .notDetermined else {
        return authorizationCode(current)
    }
    let semaphore = DispatchSemaphore(value: 0)
    final class StatusBox: @unchecked Sendable {
        var status: SFSpeechRecognizerAuthorizationStatus = .notDetermined
    }
    let box = StatusBox()
    SFSpeechRecognizer.requestAuthorization { status in
        box.status = status
        semaphore.signal()
    }
    semaphore.wait()
    return authorizationCode(box.status)
}

private func authorizationCode(_ status: SFSpeechRecognizerAuthorizationStatus) -> Int32 {
    switch status {
    case .notDetermined:
        return 0
    case .denied:
        return 1
    case .restricted:
        return 2
    case .authorized:
        return 3
    @unknown default:
        return 1
    }
}

/// An error of the bridge, its message one of the codes Rust reads
/// (`unsupported_language`, `not_authorized`, `no_recognizer`) or a reason.
private struct SpeechBridgeError: Error {
    let code: String
}

/// Transcribes `count` samples of 16 kHz mono audio on the device, in
/// `language` (a BCP-47 tag; empty: the language of the Mac). SpeechAnalyzer
/// on macOS 26, SFSpeechRecognizer before. The language's model of macOS is
/// installed by the system the first time.
@_cdecl("apple_speech_transcribe")
public func appleSpeechTranscribe(
    _ samples: UnsafePointer<Float>,
    _ count: Int,
    _ language: UnsafePointer<CChar>
) -> UnsafeMutablePointer<AppleLLMResponse> {
    let responsePtr = ResponsePointer.allocate(capacity: 1)
    responsePtr.initialize(to: AppleLLMResponse(response: nil, success: 0, error_message: nil))

    let tag = String(cString: language)
    let locale = tag.isEmpty ? Locale.current : Locale(identifier: tag)
    guard count > 0, let buffer = monoBuffer(samples, count) else {
        responsePtr.pointee.response = duplicateCString("")
        responsePtr.pointee.success = 1
        return responsePtr
    }

    final class BufferBox: @unchecked Sendable {
        let buffer: AVAudioPCMBuffer
        init(_ buffer: AVAudioPCMBuffer) { self.buffer = buffer }
    }
    let input = BufferBox(buffer)
    let box = BridgeResult()
    let semaphore = DispatchSemaphore(value: 0)
    Task.detached(priority: .userInitiated) {
        defer { semaphore.signal() }
        do {
            if #available(macOS 26.0, *) {
                if let text = try await transcribeWithAnalyzer(input.buffer, locale) {
                    box.text = text
                    return
                }
            }
            box.text = try await transcribeWithRecognizer(input.buffer, locale)
        } catch let error as SpeechBridgeError {
            box.error = error.code
        } catch {
            box.error = error.localizedDescription
        }
    }
    semaphore.wait()
    box.write(to: responsePtr)
    return responsePtr
}

/// The samples as a buffer of 16 kHz mono floats.
private func monoBuffer(_ samples: UnsafePointer<Float>, _ count: Int) -> AVAudioPCMBuffer? {
    guard
        let format = AVAudioFormat(
            commonFormat: .pcmFormatFloat32,
            sampleRate: 16_000,
            channels: 1,
            interleaved: false
        ),
        let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(count)),
        let channel = buffer.floatChannelData?[0]
    else {
        return nil
    }
    channel.update(from: samples, count: count)
    buffer.frameLength = AVAudioFrameCount(count)
    return buffer
}

/// `buffer` in `format`, converted in one pass.
private func converted(_ buffer: AVAudioPCMBuffer, to format: AVAudioFormat) throws -> AVAudioPCMBuffer {
    if buffer.format == format {
        return buffer
    }
    guard let converter = AVAudioConverter(from: buffer.format, to: format) else {
        throw SpeechBridgeError(code: "Cannot convert the audio for the recognizer of macOS")
    }
    let ratio = format.sampleRate / buffer.format.sampleRate
    let capacity = AVAudioFrameCount((Double(buffer.frameLength) * ratio).rounded(.up)) + 4_096
    guard let output = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: capacity) else {
        throw SpeechBridgeError(code: "Cannot convert the audio for the recognizer of macOS")
    }
    var given = false
    var failure: NSError?
    let status = converter.convert(to: output, error: &failure) { _, inputStatus in
        if given {
            inputStatus.pointee = .endOfStream
            return nil
        }
        given = true
        inputStatus.pointee = .haveData
        return buffer
    }
    if status == .error {
        if let failure = failure {
            throw failure
        }
        throw SpeechBridgeError(code: "Cannot convert the audio for the recognizer of macOS")
    }
    return output
}

/// Joins the pieces of a transcription, a space between two when neither
/// brings one.
private func joined(_ text: String, _ piece: String) -> String {
    if text.isEmpty {
        return piece
    }
    if piece.isEmpty || text.last?.isWhitespace == true || piece.first?.isWhitespace == true {
        return text + piece
    }
    return text + " " + piece
}

/// SpeechAnalyzer with SpeechTranscriber. `nil` when it has no model for
/// `wanted` on this Mac, so the older recognizer gets its chance.
@available(macOS 26.0, *)
private func transcribeWithAnalyzer(_ buffer: AVAudioPCMBuffer, _ wanted: Locale) async throws -> String? {
    guard let locale = await SpeechTranscriber.supportedLocale(equivalentTo: wanted) else {
        return nil
    }
    let transcriber = SpeechTranscriber(locale: locale, preset: .transcription)
    if let request = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
        try await request.downloadAndInstall()
    }
    guard let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [transcriber]) else {
        return nil
    }
    let audio = try converted(buffer, to: format)
    let analyzer = SpeechAnalyzer(modules: [transcriber])
    let collector = Task { () throws -> String in
        var text = ""
        for try await result in transcriber.results where result.isFinal {
            text = joined(text, String(result.text.characters))
        }
        return text
    }
    let (inputs, feed) = AsyncStream.makeStream(of: AnalyzerInput.self)
    feed.yield(AnalyzerInput(buffer: audio))
    feed.finish()
    if let last = try await analyzer.analyzeSequence(inputs) {
        try await analyzer.finalizeAndFinish(through: last)
    } else {
        await analyzer.cancelAndFinishNow()
    }
    return try await collector.value.trimmingCharacters(in: .whitespacesAndNewlines)
}

/// SFSpeechRecognizer, on the device only: nothing leaves the Mac.
private func transcribeWithRecognizer(_ buffer: AVAudioPCMBuffer, _ locale: Locale) async throws -> String {
    guard let recognizer = SFSpeechRecognizer(locale: locale) else {
        throw SpeechBridgeError(code: "unsupported_language")
    }
    guard recognizer.supportsOnDeviceRecognition else {
        throw SpeechBridgeError(code: "unsupported_language")
    }
    guard SFSpeechRecognizer.authorizationStatus() == .authorized else {
        throw SpeechBridgeError(code: "not_authorized")
    }
    // The answers come on this queue: the main queue never runs in the
    // transcription worker.
    recognizer.queue = OperationQueue()
    let request = SFSpeechAudioBufferRecognitionRequest()
    request.requiresOnDeviceRecognition = true
    request.shouldReportPartialResults = false
    if #available(macOS 13.0, *) {
        request.addsPunctuation = true
    }
    request.append(buffer)
    request.endAudio()

    final class Run: @unchecked Sendable {
        let lock = NSLock()
        var finished = false
        var task: SFSpeechRecognitionTask?
        let recognizer: SFSpeechRecognizer
        init(_ recognizer: SFSpeechRecognizer) { self.recognizer = recognizer }

        /// True the first time only.
        func finish() -> Bool {
            lock.lock()
            defer { lock.unlock() }
            if finished {
                return false
            }
            finished = true
            return true
        }
    }
    let run = Run(recognizer)
    return try await withCheckedThrowingContinuation { continuation in
        run.task = recognizer.recognitionTask(with: request) { result, error in
            if let error = error as NSError? {
                guard run.finish() else { return }
                // 1110: no speech in the audio, which is an empty text.
                if error.code == 1110 {
                    continuation.resume(returning: "")
                } else {
                    continuation.resume(throwing: error)
                }
                return
            }
            if let result = result, result.isFinal, run.finish() {
                continuation.resume(returning: result.bestTranscription.formattedString)
            }
        }
    }
}
