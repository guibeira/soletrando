# Validação no macOS · 2 de dezembro de 2026

Teste em macOS 15.8.3 (24H241), Apple M3 Max. O comando `uname -m` retornou `arm64`. A branch `feat/macos` e o build correspondem ao commit `c10f34e96b301928ace4927a013b60733314b456`. Os dois jobs do [GitHub Actions](https://github.com/guibeira/soletrando/actions/runs/46869888634) passaram. O teste de desktop usou o artefato Apple Silicon em `/Applications/Soletrando.app`. O ZIP interno tinha SHA-256 `029b9d3df4ffca9e9ab54c77124d3634d69527fe72dd59fc15a39bfc1b3fec38`. O executável passou em `codesign --verify --strict`. A interface do Soletrando estava em inglês.

## Resultados

| Verificação | Resultado observado |
| --- | --- |
| Instalação local | **Set up locally → Install and continue** instalou iii 0.27.0 e Voice 0.3.0 no diretório de dados do app. Os dois processos iniciaram como filhos do Soletrando. |
| Microfone, idioma e modelo | O macOS pediu acesso no primeiro acionamento. O onboarding avançou após o teste de nível. A detecção automática errou o idioma da amostra acústica. Com `pt` manual, o app preparou Whisper Tiny, aceitou a primeira transcrição e concluiu **Finish setup**. As preferências salvas registraram engine local, `pt` e `whisper-tiny`. |
| Engine remota | Em **General → Change engine**, preenchi **Address** e **Port** com o destino já usado neste Mac. Após **Connect engine**, o app gravou o modo remoto e o modelo `whisper-large-v3-turbo`. Confirmei a conexão TCP na porta 49190. |
| Reabertura | Com as preferências locais e também com as remotas, o bundle abriu diretamente em **Desktop Settings → Shortcut**. A engine remota reconectou. A local ficou offline enquanto o processo da execução anterior ocupava a porta. |
| **Hold to talk** e **Press to toggle** | Após renovar a autorização da cópia instalada e reabrir o app, ambos inseriram texto no cursor do TextEdit. O foco e o clipboard foram preservados em cada teste. |
| Indicador e foco | Com **Show indicator** ligado, surgiu uma janela de 132 × 38 durante a captura. Desapareceu ao soltar o atalho. Com a opção desligada, o modo de alternância continuou gravando sem criar a janela. O documento de teste manteve o foco nas amostragens. |
| Barra de menu | A árvore de acessibilidade mostrou um único item do Soletrando antes e durante a gravação. A dica mudou para **Soletrando — Listening** e voltou ao rótulo inicial. |
| Tentativa offline | Com a engine offline e **Show indicator** ligado, a dica da barra exibiu **Soletrando — Engine offline**. Ao usar o atalho, a janela de 132 × 38 apareceu por cerca de 1,5 segundo. O documento do TextEdit manteve o foco. |

**Limite da verificação visual.** O macOS recusou a captura da janela por esta sessão. As observações acima usam o estado do item da barra, as janelas visíveis e o foco do documento. O código do build atribui verde a **Listening** e vermelho a **Engine offline**. A cor que o macOS efetivamente exibiu na barra e no indicador permanece sem confirmação visual.

## Reprodução da falha de inserção

1. Comece com uma versão anterior do Soletrando já autorizada em **System Settings → Privacy & Security → Accessibility**. Neste Mac, essa cópia ficava em `Downloads`.
2. Encerre a versão anterior, instale o build indicado em Applications e abra-o. Conecte uma engine com modelo pronto e habilite o atalho.
3. Abra **Text input → Grant access**. Neste Mac, os Ajustes já mostravam uma entrada **Soletrando** ligada.
4. Em um documento vazio do TextEdit, dite uma frase com **Hold to talk**. Repita com **Press to toggle**. O teste reproduziu a frase “A janela azul fica perto do jardim” pelos alto-falantes do Mac para o microfone.
5. O esperado é texto no ponto de inserção. O documento ficou com zero caracteres, inclusive depois de reabrir o app. Durante uma tentativa, `tccd` registrou `Failed to match existing code requirement for subject dev.soletrando.desktop and service kTCCServiceAccessibility`. As duas cópias tinham o mesmo identificador de bundle e requisitos de assinatura ad hoc com hashes diferentes, conforme `codesign -dr -`.

### Reteste da correção de permissão

Em 2 de dezembro, reproduzi a falha com o pacote original e capturei o erro de inserção emitido depois da transcrição. Instalei uma nova compilação em `/Applications/Soletrando.app`. **Text input → Grant access** abriu o painel de Acessibilidade. O novo pacote consulta o CoreGraphics sobre a permissão de enviar eventos de teclado. Com a entrada antiga ainda ligada, a captura e a transcrição funcionaram, a inserção indicou permissão insuficiente e o documento de teste permaneceu com os mesmos quatro caracteres. A validação de escrita requer que o macOS autorize a cópia instalada.

O pacote extraído do novo ZIP e o app instalado passaram na verificação de assinatura e apresentaram o mesmo requisito de código. O empacotador também foi testado com uma identidade de assinatura inexistente. Nesse caso ele retornou erro, como esperado. Formatação, Clippy com avisos tratados como erros e os oito testes habilitados passaram no Mac.

Depois que o usuário removeu e adicionou o app nos Ajustes, reabri a cópia de `/Applications` e repeti os dois modos com a engine remota. Nos dois, o item da barra mostrou **Listening**, o TextEdit manteve o foco durante a captura e o contador do clipboard permaneceu em 2776. Nenhuma das duas tentativas inseriu a frase e o app registrou dois erros de permissão na etapa de inserção.

O interruptor de Acessibilidade estava ligado. **Mostrar no Finder** na própria entrada revelou `/Applications/Soletrando.app`. A consulta somente de leitura à autorização de `dev.soletrando.desktop` mostrou que ela ainda exigia um dos dois hashes da cópia universal em `Downloads` (`9269a48c…` ou `3628d864…`). O aplicativo instalado tinha o hash `9064e22f…`. O serviço de privacidade do macOS registrou a recusa de `kTCCServicePostEvent` para o executável em `/Applications`.

### Recuperação e resultado no TextEdit

1. Encerrei o app pelo menu **Quit Soletrando**. Com autorização do usuário, executei `tccutil reset Accessibility dev.soletrando.desktop` e confirmei a remoção da entrada antiga.
2. Abri `/Applications/Soletrando.app` e acionei **Text input → Grant access**. Após a autorização nos Ajustes, o macOS registrou tanto Acessibilidade quanto envio de eventos para a assinatura da cópia instalada (`9064e22f…`). Encerrei e reabri o app.
3. Em dois documentos de teste, posicionei o cursor entre os colchetes de `ANTES[]DEPOIS` e usei o atalho global com a engine remota. **Hold to talk** inseriu 132 caracteres entre os marcadores e **Press to toggle** inseriu 84. O TextEdit manteve o foco durante a captura e na leitura do resultado. O contador da área de transferência permaneceu em 2778 durante o primeiro teste e em 2780 durante o segundo.

Os dois testes confirmaram escrita no cursor. As palavras de referência “janela”, “azul” e “jardim” não apareceram nas transcrições da amostra reproduzida pelo alto-falante. Ao terminar, restaurei **Hold to talk** e confirmei **Show indicator** ligado.

## Reprodução da falha de reconexão local

1. Conclua o onboarding com **Set up locally** e **Finish setup**.
2. No menu do microfone, selecione **Quit Soletrando**. A interface fecha. Neste teste, `ps` mostrou que iii e Voice continuavam ativos com PPID 1, e `lsof` mostrou iii ouvindo em `127.0.0.1:54862`. A porta é escolhida na instalação.
3. Abra `/Applications/Soletrando.app` novamente. O esperado é voltar a **Desktop Settings** com a engine disponível. A janela correta abriu, mas a barra mostrou **Engine offline**.
4. Para confirmar a causa, encerrei apenas os dois processos iniciados pelo teste e reabri o app. A engine voltou a ficar disponível e os novos processos tinham o Soletrando como pai.

## Reprodução da detecção de idioma

1. No onboarding local, deixe **System default** como entrada. Neste Mac, a entrada era um HyperX Quadcast.
2. Na etapa de idioma, acione **Record a sample** e reproduza uma frase em português pelos alto-falantes do Mac com a voz Luciana. Usei frases como “Hoje pela manhã eu abri a janela para ouvir o canto dos pássaros”.
3. O esperado era português. Em duas capturas, o log do Whisper Tiny registrou `en` e `nn`. O resultado vale para a reprodução acústica neste ambiente. Usei **Choose another language** e informei `pt` para concluir o fluxo.

## Comparação com o Penpot

No arquivo **Soletrando** da Zora, a página **04 · Desktop settings** especifica as seções Shortcut, Microphone, Transcription, Text input, General e History, além dos quadros **Floating indicator · States**, **System tray menu** e **System tray icon states**. O app tem controles correspondentes para ditado e indicador. No design, os modos se chamam **Hold to speak** e **Press to start and stop**. No build, os rótulos são **Hold to talk** e **Press to toggle**, como solicitado para o teste.

O navegador confirmou **MCP connected** após **MCP → Connect here**. A leitura do painel de páginas no navegador mostrou **00 · Flows and handoff**, **00 · Design system**, **01 · Desktop setup**, **02 · iOS app**, **03 · Android app** e **04 · Desktop settings**. O túnel respondeu em `http://localhost:9001` e ficou aberto na sessão tmux `soletrando-penpot`. A listagem via MCP do CLI ficou pendente da configuração local da URL da conta.

## Configuração do atalho com uma tecla

No pacote de teste para Apple Silicon, abri **Shortcut → Change shortcut** e enviei à janela os eventos de pressionar e soltar **Right Option**. A janela fechou ao soltar e as preferências registraram a tecla física 61, sem modificadores adicionais. Reabri o pacote e repeti o teste. A cópia de teste usou um identificador separado para preservar as permissões da instalação em uso.

Nos testes da ponte nativa, o seletor também aceitou **Left Option**, **Fn / Globe**, **F19** e a letra **X** isoladamente. Esc preservou o atalho anterior. Um conflito permitiu escolher outra combinação. A preferência numérica antiga para F8 continuou funcional. Com eventos de modificadores controlados, uma pressão prolongada de **Right Option** acionou e encerrou o modo de segurar. Um toque acionou o modo de alternar. Uma pressão no lado esquerdo e a adição de Shift durante o intervalo inicial não dispararam o ditado.

Com o TextEdit em foco, um teste inicial observou uma ativação e uma liberação em cada modo. A repetição em uma cópia de teste sem a autorização de Acessibilidade da instalação não reproduziu a ativação de forma consistente. O ditado de ponta a ponta com a nova tecla precisa de reteste na instalação autorizada. Formatação, Clippy, os oito testes Rust habilitados e a verificação da assinatura do pacote passaram.

Após reiniciar o Mac, a versão com o seletor de uma tecla estava aberta pela pasta do projeto, enquanto a autorização ainda correspondia à versão anterior em Aplicativos. Instalei a atualizada em `/Applications/Soletrando.app`, renovei apenas a autorização de Acessibilidade do bundle e reabri o app. O macOS passou a autorizar a solicitação de envio de teclas do processo instalado. O atalho salvo era **Right Control** em **Hold to talk**. O usuário confirmou que voltou a funcionar.

## Teste de integração complementar

O teste `published_voice_installs_and_transcribes_through_iii` passou no Mac em diretório isolado. Usou um WAV sintético em português, mono, PCM16 a 16 kHz. Instalou os binários publicados, obteve um resultado de detecção, preparou Whisper Tiny e transcreveu pelos clientes local e remoto em loopback usando Metal. A asserção de idioma desse teste aceita qualquer código não vazio.

Ao terminar, restaurei as preferências remotas anteriores, com o modo de segurar e **Show indicator** ligado. O modelo local permaneceu instalado.
## Onboarding de permissões no macOS · 2 de dezembro de 2026

Validação em Apple Silicon, com o pacote aberto pelo Finder/LaunchServices em `/Applications/Soletrando.app`. O app conectou à engine remota por endereço e porta. Depois da autorização de microfone, chegou a **Allow text input** sem exigir gravação de teste. O teste de integração com os binários publicados também transcreveu um WAV pelas conexões local e remota.

Para reproduzir o bloqueio de Acessibilidade entre builds ad hoc, autorize uma versão em **Privacy & Security → Accessibility**, substitua-a por um build diferente e abra o onboarding. Neste Mac, o interruptor continuava ligado. A autorização de Acessibilidade correspondia à assinatura do executável anterior, enquanto a autorização de microfone já correspondia à versão instalada. **Continue** ficou desabilitado. A correção para essa instalação é remover a entrada antiga com **−** e adicionar o aplicativo de **Applications** com **+**. Em uma instalação autorizada, voltar ao app deve mostrar **Allowed** e habilitar **Continue**.
