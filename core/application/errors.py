"""Erros de domínio. A camada HTTP traduz `status` + mensagem para HTTPException.

A aplicação não importa FastAPI: um script, a bandeja ou um teste pode chamar
os casos de uso e receber exceções com significado, não códigos HTTP.
"""
from __future__ import annotations


class DomainError(Exception):
    status = 400


class ScanInvalid(DomainError):
    status = 400


class CheckLimitExceeded(DomainError):
    status = 400


class UnmappedRepo(DomainError):
    status = 400


class RemoteTimeout(DomainError):
    status = 504


class RemoteBranchMissing(DomainError):
    status = 502


class RemoteFailed(DomainError):
    status = 502


class UpdateFailed(DomainError):
    status = 502
