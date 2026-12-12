#ifndef apple_intelligence_bridge_h
#define apple_intelligence_bridge_h

// C-compatible function declarations for Swift bridge

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    char* response;
    int success; // 0 for failure, 1 for success
    char* error_message; // Only valid when success = 0
} AppleLLMResponse;

// Check if Apple Intelligence is available on the device
int is_apple_intelligence_available(void);

// Process text using Apple's on-device LLM with separate system prompt and user content
AppleLLMResponse* process_text_with_system_prompt_apple(const char* system_prompt, const char* user_content, int max_tokens);

// klythi: why Apple Intelligence can or cannot answer (0 available)
int apple_intelligence_status(void);

// klythi: one answer of Apple Intelligence to text, following instructions
AppleLLMResponse* apple_text_respond(const char* instructions, const char* text);

// klythi: 2 SpeechAnalyzer, 1 SFSpeechRecognizer on the device, 0 none
int apple_speech_engine(void);

// klythi: speech recognition permission (3 granted), and asking for it
int apple_speech_authorization(void);
int apple_speech_request_authorization(void);

// klythi: transcribes 16 kHz mono samples on the device, in language
AppleLLMResponse* apple_speech_transcribe(const float* samples, long count, const char* language);

// Free memory allocated by the Apple LLM response
void free_apple_llm_response(AppleLLMResponse* response);

#ifdef __cplusplus
}
#endif

#endif /* apple_intelligence_bridge_h */