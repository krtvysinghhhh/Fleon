const vscode = require('vscode');
const {LanguageClient} = require('vscode-languageclient/node');
let client;
exports.activate = async context => {
  const workspace = vscode.workspace.workspaceFolders?.[0];
  if (!workspace) return;
  const configured = vscode.workspace.getConfiguration('fleon').get('lspPath', 'tools/lsp.py');
  const script = vscode.Uri.joinPath(workspace.uri, configured).fsPath;
  client = new LanguageClient('fleon', 'Fleon Language Server',
    {command: process.env.PYTHON || 'python3', args: [script]},
    {documentSelector: [{scheme:'file', language:'fleon'}]});
  context.subscriptions.push(client);
  await client.start();
};
exports.deactivate = () => client?.stop();
