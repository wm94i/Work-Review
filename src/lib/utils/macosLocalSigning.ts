import { invoke } from '@tauri-apps/api/core';
import { relaunch } from '@tauri-apps/plugin-process';
import { confirm } from '$lib/stores/confirm.ts';
import { showToast } from '$lib/stores/toast.ts';
import { t } from '$lib/i18n/index.ts';

export type CodeSignatureKind = 'adHoc' | 'developerId' | 'localCertificate' | 'unknown';

export interface MacosLocalSigningStatus {
  supported: boolean;
  canEnable: boolean;
  canReplaceBundle: boolean;
  signatureKind: CodeSignatureKind;
  isLocalSigned: boolean;
  isManagedLocalSigner: boolean;
  hasKeychainIdentity: boolean;
  leafAuthority: string | null;
  bundlePath: string | null;
  unavailableReason: string | null;
}

export interface MacosLocalSigningActionResult {
  status: string;
  requiresRelaunch: boolean;
  message: string;
}

export async function fetchMacosLocalSigningStatus(): Promise<MacosLocalSigningStatus | null> {
  try {
    const result = await invoke<MacosLocalSigningStatus | null>('get_macos_local_signing_status');
    if (!result || typeof result !== 'object' || !result.supported) {
      return null;
    }
    return result;
  } catch {
    return null;
  }
}

export function getUnavailableReasonKey(reason: string | null | undefined): string {
  switch (reason) {
    case 'not_app_bundle':
      return 'localSigning.unavailableNotAppBundle';
    case 'readonly_volume':
      return 'localSigning.unavailableReadonlyVolume';
    case 'translocated':
      return 'localSigning.unavailableTranslocated';
    case 'not_writable':
      return 'localSigning.unavailableNotWritable';
    default:
      return 'localSigning.statusUnavailable';
  }
}

export async function confirmAndEnableMacosLocalSigning(options: {
  hasGrantedPermissions?: boolean;
} = {}): Promise<'enabled' | 'cancelled' | 'failed'> {
  const confirmed = await confirm({
    title: t('localSigning.enableConfirmTitle'),
    message: t(
      options.hasGrantedPermissions
        ? 'localSigning.enableConfirmBodyGranted'
        : 'localSigning.enableConfirmBody',
    ),
    confirmText: t('localSigning.enableConfirmAction'),
    cancelText: t('common.cancel'),
    tone: 'info',
  });
  if (!confirmed) {
    return 'cancelled';
  }

  try {
    const result = await invoke<MacosLocalSigningActionResult>('enable_macos_local_signing');
    if (result?.status === 'enabled') {
      showToast(t('localSigning.enabledRelaunching'), 'success');
      if (result.requiresRelaunch) {
        try {
          await relaunch();
        } catch (error) {
          console.error('本机签名启用后重启失败:', error);
          showToast(
            t('settingsGeneral.permissionsRelaunchFailed', { error: String(error) }),
            'error',
          );
        }
      }
      return 'enabled';
    }
    if (result?.status === 'cancelled') {
      showToast(t('localSigning.cancelled'), 'info');
      return 'cancelled';
    }
    showToast(result?.message || t('localSigning.enableFailed'), 'error');
    return 'failed';
  } catch (error) {
    console.error('开启本机签名证书失败:', error);
    showToast(t('localSigning.enableFailed'), 'error');
    return 'failed';
  }
}

export async function confirmAndRemoveMacosLocalSigning(): Promise<'removed' | 'cancelled' | 'failed'> {
  const confirmed = await confirm({
    title: t('localSigning.removeConfirmTitle'),
    message: t('localSigning.removeConfirmBody'),
    confirmText: t('localSigning.removeConfirmAction'),
    cancelText: t('common.cancel'),
    tone: 'warning',
  });
  if (!confirmed) {
    return 'cancelled';
  }

  try {
    const result = await invoke<MacosLocalSigningActionResult>('remove_macos_local_signing');
    if (result?.status === 'removed') {
      showToast(t('localSigning.removed'), 'success');
      return 'removed';
    }
    showToast(result?.message || t('localSigning.removeFailed'), 'error');
    return 'failed';
  } catch (error) {
    console.error('移除本机签名证书失败:', error);
    showToast(t('localSigning.removeFailed'), 'error');
    return 'failed';
  }
}
