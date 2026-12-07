# Vozes de referência do Qwen3-TTS

O Qwen3-TTS Base só fala clonando uma voz. Cada `.json` guarda o que o modelo precisa de
um trecho de referência, sem o áudio: `locutor` (vetor de 1024 números do codificador de
locutor), `codigos` (códigos do codec, 16 grupos por quadro de 80 ms) e `texto` (a
transcrição do trecho).

| Voz | Origem | Trecho |
|---|---|---|
| `clara` | CML-TTS, português, split `test`, locutor 12114, linha 62 | primeiros 5,2 s |
| `tomas` | CML-TTS, português, split `test`, locutor 12287, linha 22 | primeiros 9,8 s |

CML-TTS (`ylacombe/cml-tts` no Hugging Face): audiolivros do LibriVox, licença
**CC BY 4.0**. Oliveira et al., "CML-TTS: A Multilingual Dataset for Speech Synthesis in
Low-Resource Languages", 2023. As transcrições foram conferidas com o Whisper e escritas
por extenso (`vinte`, não `20`).

Os arquivos são derivados do trecho (vetor e códigos), não regravações dele.
