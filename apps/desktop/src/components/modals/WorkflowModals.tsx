/**
 * 改动类弹窗：接入项目、本地改动、升级、同名冲突、迁移密钥。实现在 `./workflow/`。
 *
 * 每个弹窗按它处理的对象换 `key`：换了对象就重新开始，不带着上一个对象的选项和计划。
 */
import { ConflictModal as Conflict, type ConflictModalProps } from "./workflow/ConflictModal";
import { DriftModal as Drift, type DriftModalProps } from "./workflow/DriftModal";
import { OnboardModal as Onboard, type OnboardModalProps } from "./workflow/OnboardModal";
import {
  SecretMigrateModal as SecretMigrate,
  type SecretMigrateModalProps,
} from "./workflow/SecretMigrateModal";
import { UpgradeModal as Upgrade, type UpgradeModalProps } from "./workflow/UpgradeModal";

export function OnboardModal(props: OnboardModalProps) {
  return <Onboard key={props.projectRoot} {...props} />;
}

export function DriftModal(props: DriftModalProps) {
  return <Drift key={`${props.projectRoot}\n${props.asset}`} {...props} />;
}

export function UpgradeModal(props: UpgradeModalProps) {
  return <Upgrade key={`${props.projectRoot}\n${props.asset}`} {...props} />;
}

export function ConflictModal(props: ConflictModalProps) {
  return <Conflict key={`${props.projectRoot}\n${props.asset}`} {...props} />;
}

export function SecretMigrateModal(props: SecretMigrateModalProps) {
  return <SecretMigrate key={props.findingId} {...props} />;
}
