/**
 * Google Apps Script web app: returns a new Google Meet link as plain text.
 * Called by the Buzz workflow in ../buzz-workflow/meet.yaml.
 *
 * Setup: link the script to a standard Google Cloud project with the Google Meet
 * REST API enabled, add a script property BUZZ_SECRET, then deploy as a web app.
 */
function doPost(e) {
  const secret = PropertiesService.getScriptProperties().getProperty('BUZZ_SECRET');
  const data = JSON.parse((e.postData && e.postData.contents) || '{}');
  if (!secret || data.secret !== secret) {
    return ContentService.createTextOutput('unauthorized');
  }
  const resp = UrlFetchApp.fetch('https://meet.googleapis.com/v2/spaces', {
    method: 'post',
    contentType: 'application/json',
    payload: JSON.stringify({ config: { accessType: 'TRUSTED' } }),
    headers: { Authorization: 'Bearer ' + ScriptApp.getOAuthToken() },
    muteHttpExceptions: true
  });
  if (resp.getResponseCode() !== 200) {
    return ContentService.createTextOutput('error ' + resp.getResponseCode());
  }
  return ContentService.createTextOutput(JSON.parse(resp.getContentText()).meetingUri);
}
