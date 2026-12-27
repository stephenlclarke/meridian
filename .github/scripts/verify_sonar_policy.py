"""Verify the effective main new-code baseline before publishing an analysis."""
import base64
import json
import os
import urllib.request

token = os.environ.get("SONAR_TOKEN")
if not token:
    raise SystemExit('SONAR_TOKEN is required for main analysis')
url = 'https://sonarcloud.io/api/settings/values?component=stephenlclarke_Meridian&keys=sonar.leak.period'
authorization = base64.b64encode((token + ':').encode()).decode()
request = urllib.request.Request(url, headers={'Authorization': 'Basic ' + authorization})
with urllib.request.urlopen(request, timeout=30) as response:
    settings = json.load(response)['settings']
if not any(item['key'] == 'sonar.leak.period' and item.get('value') == 'previous_version' for item in settings):
    raise SystemExit('Sonar new-code policy must be Previous version')
print('Verified: Previous version')
